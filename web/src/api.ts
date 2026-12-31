import type { LogsPage, LogsQuery, Project } from "./types"

export class ApiError extends Error {
  readonly status: number | undefined
  constructor(message: string, status?: number) {
    super(message)
    this.name = "ApiError"
    this.status = status
  }
}

async function requestJson<T>(path: string, signal?: AbortSignal): Promise<T> {
  let res: Response
  try {
    res = await fetch(path, {
      signal,
      credentials: "same-origin",
      cache: "no-store",
      headers: { Accept: "application/json" },
    })
  } catch (err) {
    if (signal?.aborted) throw err
    throw new ApiError("无法连接日志服务,请检查网络后重试")
  }
  if (!res.ok) {
    let detail = ""
    try {
      const body: unknown = await res.json()
      if (
        body &&
        typeof body === "object" &&
        typeof (body as { error?: unknown }).error === "string"
      ) {
        detail = (body as { error: string }).error
      }
    } catch {
      // 响应体不是 JSON 时忽略,使用状态码兜底
    }
    if (res.status === 401 || res.status === 403) {
      throw new ApiError(
        "需要管理员认证。请刷新页面,在浏览器弹出的认证框中输入 Basic 凭据",
        res.status,
      )
    }
    throw new ApiError(detail || `请求失败(HTTP ${res.status})`, res.status)
  }
  return (await res.json()) as T
}

export async function fetchProjects(signal?: AbortSignal): Promise<Project[]> {
  const body = await requestJson<{ projects?: unknown }>("/api/projects", signal)
  if (!Array.isArray(body.projects)) {
    throw new ApiError("项目列表响应格式不正确")
  }
  return body.projects as Project[]
}

/** 组装 GET /api/logs 查询参数:from/to 为 UTC 毫秒整数,空的可选项省略。 */
export function buildLogsParams(query: LogsQuery): URLSearchParams {
  const params = new URLSearchParams()
  params.set("project_id", query.project_id)
  params.set("from", String(Math.round(query.from)))
  params.set("to", String(Math.round(query.to)))
  const optional: Array<[string, string | null | undefined]> = [
    ["environment", query.environment],
    ["level", query.level],
    ["user_id", query.user_id],
    ["session_id", query.session_id],
    ["q", query.q],
    ["cursor", query.cursor],
  ]
  for (const [key, value] of optional) {
    const trimmed = value?.trim()
    if (trimmed) params.set(key, trimmed)
  }
  return params
}

export async function fetchLogs(
  query: LogsQuery,
  signal?: AbortSignal,
): Promise<LogsPage> {
  const params = buildLogsParams(query)
  const body = await requestJson<{
    items?: unknown
    next_cursor?: unknown
  }>(`/api/logs?${params.toString()}`, signal)
  if (!Array.isArray(body.items)) {
    throw new ApiError("日志响应格式不正确")
  }
  const nextCursor =
    typeof body.next_cursor === "string" && body.next_cursor.length > 0
      ? body.next_cursor
      : null
  return { items: body.items as LogsPage["items"], next_cursor: nextCursor }
}