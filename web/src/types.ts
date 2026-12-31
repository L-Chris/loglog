export interface Project {
  id: string
  name: string
}

export type Level = "debug" | "info" | "warn" | "error"
export type Platform = "web" | "rust"

export type ContextValue = string | number | boolean

/** GET /api/logs 返回的单条日志,包含详情所需的全部字段。 */
export interface LogItem {
  event_id: string
  /** RFC 3339 UTC,毫秒精度,如 2026-12-30T10:00:03.021Z */
  timestamp: string
  /** 服务端接收时间,UTC 毫秒整数 */
  received_at: number
  level: Level
  message: string
  user_id?: string | null
  session_id?: string | null
  context?: Record<string, ContextValue> | null
  project_id: string
  platform: Platform
  environment: string
  release?: string | null
}

export interface LogsPage {
  items: LogItem[]
  next_cursor: string | null
}

export interface LogsQuery {
  project_id: string
  environment?: string
  /** UTC 毫秒整数 */
  from: number
  /** UTC 毫秒整数 */
  to: number
  level?: Level | ""
  user_id?: string
  session_id?: string
  q?: string
  cursor?: string | null
}

/** 时间范围:滚动预设(相对当前时刻)或固定自定义区间。 */
export type TimeRange =
  | { kind: "preset"; ms: number }
  | { kind: "custom"; from: number; to: number }

export interface Filters {
  environment: string
  level: Level | ""
  user_id: string
  session_id: string
  q: string
  range: TimeRange
}

export const HOUR = 3_600_000
export const DAY = 24 * HOUR

export function defaultFilters(): Filters {
  return {
    environment: "",
    level: "",
    user_id: "",
    session_id: "",
    q: "",
    range: { kind: "preset", ms: DAY },
  }
}

export function resolveRange(
  range: TimeRange,
  now: number,
): { from: number; to: number } {
  if (range.kind === "preset") return { from: now - range.ms, to: now }
  return { from: range.from, to: range.to }
}