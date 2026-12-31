function pad(n: number, width = 2): string {
  return String(n).padStart(width, "0")
}

/** 完整本地时间:2026-12-30 18:00:03.021 */
export function formatFull(ms: number): string {
  const d = new Date(ms)
  return (
    `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ` +
    `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`
  )
}

/** 列表用紧凑本地时间:12-30 18:00:03.021 */
export function formatTableTime(ms: number): string {
  const d = new Date(ms)
  return (
    `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ` +
    `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`
  )
}

/** 列表时间的分段形式,供窄屏隐藏毫秒、日期另起一行。 */
export function formatTimeParts(ms: number): {
  date: string
  clock: string
  millis: string
} {
  const d = new Date(ms)
  return {
    date: `${pad(d.getMonth() + 1)}-${pad(d.getDate())}`,
    clock: `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`,
    millis: `.${pad(d.getMilliseconds(), 3)}`,
  }
}

/** 顶栏“更新于”用的时钟:18:00:03 */
export function formatClock(ms: number): string {
  const d = new Date(ms)
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

/** RFC 3339 毫秒 UTC 字符串转毫秒数;非法输入返回 NaN。 */
export function parseTimestamp(rfc3339: string): number {
  return Date.parse(rfc3339)
}

/** 接收时间与发生时间的偏差,正数表示接收晚于发生。 */
export function formatSkew(receivedAt: number, timestamp: string): string {
  const occurred = parseTimestamp(timestamp)
  if (Number.isNaN(occurred)) return "—"
  const diff = receivedAt - occurred
  const sign = diff > 0 ? "+" : ""
  if (Math.abs(diff) < 1000) return `${sign}${diff} ms`
  return `${sign}${(diff / 1000).toFixed(3)} s`
}

/** 毫秒数转 datetime-local 输入值(本地时区,秒精度)。 */
export function toDatetimeLocal(ms: number): string {
  const d = new Date(ms)
  return (
    `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` +
    `T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
  )
}

/** datetime-local 输入值按本地时区解析为毫秒数;空或非法返回 null。 */
export function fromDatetimeLocal(value: string): number | null {
  if (!value) return null
  const ms = new Date(value).getTime()
  return Number.isNaN(ms) ? null : ms
}

export function platformLabel(platform: string): string {
  if (platform === "web") return "Web"
  if (platform === "rust") return "Rust"
  return platform
}