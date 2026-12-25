use std::borrow::Cow;
use std::fmt::Display;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::IpAddr;
use std::path::Path;
use std::sync::OnceLock;

use crate::utils::ip2region::header::{
    HEADER_INFO_LENGTH, Header, IpVersion, VECTOR_INDEX_COLS, VECTOR_INDEX_LENGTH,
    VECTOR_INDEX_SIZE,
};

use crate::utils::ip2region::error::{Ip2RegionError, Result};
use crate::utils::ip2region::ip_value::{CompareExt, IpValueExt};

pub struct Searcher {
    pub filepath: String,
    pub cache_policy: CachePolicy,
    pub header: Header,
    vector_cache: OnceLock<Vec<u8>>,
    full_cache: OnceLock<Vec<u8>>,
}

#[derive(PartialEq, Debug, Copy, Clone)]
pub enum CachePolicy {
    NoCache,
    VectorIndex,
    FullMemory,
}

impl Searcher {
    pub fn new(filepath: String, cache_policy: CachePolicy) -> Result<Self> {
        let mut file = File::open(Path::new(&filepath))?;
        let mut buf = [0; HEADER_INFO_LENGTH];
        file.read_exact(&mut buf)?;

        let header = Header::try_from(&buf)?;

        Ok(Self {
            filepath,
            cache_policy,
            header,
            vector_cache: OnceLock::new(),
            full_cache: OnceLock::new(),
        })
    }

    pub fn search<T>(&self, ip: T) -> Result<String>
    where
        T: IpValueExt + Display,
    {
        let ip = ip.to_ipaddr()?;

        let (il0, il1) = match (ip, self.header.ip_version()) {
            (IpAddr::V6(ip), IpVersion::V6) => (ip.octets()[0], ip.octets()[1]),
            (IpAddr::V4(ip), IpVersion::V4) => (ip.octets()[0], ip.octets()[1]),
            (_, IpVersion::V4) => return Err(Ip2RegionError::OnlyIPv4Version),
            (_, IpVersion::V6) => return Err(Ip2RegionError::OnlyIPv6Version),
        };

        let start_point = VECTOR_INDEX_SIZE * ((il0 as usize) * VECTOR_INDEX_COLS + (il1 as usize));
        let vector_index = self.vector_index()?;
        let start_ptr =
            u32::from_le_bytes(vector_index[start_point..start_point + 4].try_into()?) as usize;
        let end_ptr =
            u32::from_le_bytes(vector_index[start_point + 4..start_point + 8].try_into()?) as usize;

        // As in upstream, zero vector pointers mean this prefix has no source data.
        if start_ptr == 0 || end_ptr == 0 {
            return Ok(String::new());
        }

        // Binary search the segment index to get the region
        let segment_index_size = self.header.segment_index_size();
        let ip_bytes_len = self.header.ip_bytes_len();
        let ip_end_offset = ip_bytes_len * 2;

        let mut left: usize = 0;
        let mut right: usize = (end_ptr - start_ptr) / segment_index_size;

        while left <= right {
            let mid = (left + right) >> 1;
            let offset = start_ptr + mid * segment_index_size;
            let buffer_ip_value = self.read_buf(offset, segment_index_size)?;
            if ip.ip_lt(Cow::Borrowed(&buffer_ip_value[0..ip_bytes_len])) {
                let Some(m) = mid.checked_sub(1) else { break };
                right = m;
            } else if ip.ip_gt(Cow::Borrowed(&buffer_ip_value[ip_bytes_len..ip_end_offset])) {
                left = mid + 1;
            } else {
                let data_length = u16::from_le_bytes([
                    buffer_ip_value[ip_end_offset],
                    buffer_ip_value[ip_end_offset + 1],
                ]);
                let data_offset = u32::from_le_bytes(
                    buffer_ip_value[ip_end_offset + 2..ip_end_offset + 6].try_into()?,
                );
                let result = String::from_utf8(
                    self.read_buf(data_offset as usize, data_length as usize)?
                        .to_vec(),
                )?;
                return Ok(result);
            }
        }
        // From xdb 3.0 version no matched IP result change to empty string,
        // so users should check string is empty.
        //
        // Err(Ip2RegionError::NoMatchedIP)
        Ok(String::new())
    }

    pub fn vector_index(&self) -> Result<Cow<'_, [u8]>> {
        if self.cache_policy.eq(&CachePolicy::NoCache) {
            return self.read_buf(HEADER_INFO_LENGTH, VECTOR_INDEX_LENGTH);
        }

        match self.vector_cache.get() {
            None => {
                let data = self
                    .read_buf(HEADER_INFO_LENGTH, VECTOR_INDEX_LENGTH)?
                    .to_vec();
                let _ = self.vector_cache.set(data).inspect_err(|_| {});

                // Safety: vector cache checked and set for empty before
                let cache = self.vector_cache.get().unwrap();
                Ok(Cow::Borrowed(cache))
            }
            Some(cache) => Ok(Cow::Borrowed(cache)),
        }
    }

    pub fn read_buf(&self, offset: usize, size: usize) -> Result<Cow<'_, [u8]>> {
        if self.cache_policy.ne(&CachePolicy::FullMemory) {
            let mut file = File::open(&self.filepath)?;
            file.seek(SeekFrom::Start(offset as u64))?;

            let mut buf = vec![0u8; size];
            file.take(size as u64).read_exact(&mut buf)?;
            return Ok(Cow::from(buf));
        }

        match self.full_cache.get() {
            None => {
                let mut file = File::open(&self.filepath)?;
                let mut buf = Vec::new();
                file.read_to_end(&mut buf)?;
                let _ = self.full_cache.set(buf).inspect_err(|_| {});

                // Safety: FULL_CACHE checked and set for empty before
                let cache = self.full_cache.get().unwrap();
                Ok(Cow::from(&cache[offset..offset + size]))
            }
            Some(cache) => {
                let data = Cow::from(&cache[offset..offset + size]);
                Ok(data)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use tempfile::NamedTempFile;

    use super::*;

    fn test_database(version: IpVersion, prefix: [u8; 2]) -> NamedTempFile {
        let data_offset = HEADER_INFO_LENGTH + VECTOR_INDEX_LENGTH;
        let mut bytes = vec![0; data_offset];
        let regions = ["first", "中国|广东省|深圳市|0|CN", "last"];
        let mut offsets = Vec::new();
        for region in regions {
            offsets.push(bytes.len() as u32);
            bytes.extend_from_slice(region.as_bytes());
        }

        // Three segments under one prefix exercise both directions of the binary search.
        let first = bytes.len() as u32;
        for (i, region) in regions.iter().enumerate() {
            for end in [0, 255] {
                let mut address = vec![0; version.ip_bytes_len()];
                address[..2].copy_from_slice(&prefix);
                let len = address.len();
                address[len - 2] = i as u8 + 1;
                address[len - 1] = end;
                if version == IpVersion::V4 {
                    address.reverse();
                }
                bytes.extend(address);
            }
            bytes.extend((region.len() as u16).to_le_bytes());
            bytes.extend(offsets[i].to_le_bytes());
        }
        let last = (bytes.len() - version.segment_index_size()) as u32;
        bytes[0..2].copy_from_slice(&3u16.to_le_bytes());
        bytes[2..4].copy_from_slice(&1u16.to_le_bytes());
        // Make an accidental IPv4 lookup at offset zero match the header as a segment.
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        bytes[8..12].copy_from_slice(&first.to_le_bytes());
        bytes[12..16].copy_from_slice(&last.to_le_bytes());
        bytes[16..18].copy_from_slice(&(version as u16).to_le_bytes());
        bytes[18..20].copy_from_slice(&4u16.to_le_bytes());
        // A zero vector must not be dereferenced as an IPv6 segment in the header.
        bytes[32..34].copy_from_slice(&1u16.to_le_bytes());
        bytes[34..38].copy_from_slice(&u32::MAX.to_le_bytes());
        for (key, start, end) in [(prefix, first, last), ([4, 1], 0, last), ([4, 2], first, 0)] {
            let offset =
                HEADER_INFO_LENGTH + VECTOR_INDEX_SIZE * usize::from(u16::from_be_bytes(key));
            bytes[offset..offset + 4].copy_from_slice(&start.to_le_bytes());
            bytes[offset + 4..offset + 8].copy_from_slice(&end.to_le_bytes());
        }
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(&bytes).unwrap();
        file
    }

    #[test]
    fn searches_ipv4_and_ipv6_segments_and_skips_missing_vectors() {
        for (version, prefix, hits, missing) in [
            (
                IpVersion::V4,
                [1, 1],
                ["1.1.1.0", "1.1.2.42", "1.1.3.255"],
                ["4.0.0.1", "4.1.0.1", "4.2.0.1"],
            ),
            (
                IpVersion::V6,
                [0x20, 1],
                ["2001::100", "2001::22a", "2001::3ff"],
                ["400::1", "401::1", "402::1"],
            ),
        ] {
            let file = test_database(version, prefix);
            for policy in [
                CachePolicy::NoCache,
                CachePolicy::VectorIndex,
                CachePolicy::FullMemory,
            ] {
                let searcher =
                    Searcher::new(file.path().to_str().unwrap().to_owned(), policy).unwrap();
                assert_eq!(searcher.search(hits[0]).unwrap(), "first");
                let middle = match hits[1].parse::<IpAddr>().unwrap() {
                    IpAddr::V4(ip) => searcher.search(u32::from(ip)),
                    IpAddr::V6(ip) => searcher.search(u128::from(ip)),
                };
                assert_eq!(middle.unwrap(), "中国|广东省|深圳市|0|CN");
                assert_eq!(searcher.search(hits[2]).unwrap(), "last");
                for ip in missing {
                    assert_eq!(searcher.search(ip).unwrap(), "", "{ip}, {policy:?}");
                }
            }
        }
    }
}
