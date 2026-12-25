import request from '@/utils/request'
import type { Protocol } from '@/types/api'
import type { Route, RouteForm } from '@/types/route'

export function routeApi(protocol: Protocol) {
  const path = protocol === 'HTTP' ? '/http_route' : '/dns_route'
  const idKey = protocol === 'HTTP' ? 'http_route_id' : 'route_id'

  return {
    list: () => request.get<Route[]>(path),
    create: (data: RouteForm) => request.post<Route>(path, data),
    update: (id: number, data: RouteForm) => request.patch<Route>(path, { ...data, [idKey]: id }),
    delete: (id: number) => request.delete<boolean>(path, { data: { [idKey]: id } }),
  }
}
