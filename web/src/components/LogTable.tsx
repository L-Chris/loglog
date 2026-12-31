import type { LogItem } from "../types"
import { formatFull, formatTimeParts, platformLabel } from "../format"
import { LevelBadge } from "./LevelBadge"

interface Props {
  items: LogItem[]
  selectedId: string | null
  loading: boolean
  onSelect: (item: LogItem) => void
}

export function LogTable({ items, selectedId, loading, onSelect }: Props) {
  return (
    <div
      className={`table-wrap${loading ? " is-loading" : ""}`}
      aria-busy={loading}
    >
      <table className="log-table">
        <thead>
          <tr>
            <th className="col-time">接收时间</th>
            <th className="col-level">级别</th>
            <th className="col-message">消息</th>
            <th className="col-user">用户</th>
            <th className="col-platform">平台</th>
            <th className="col-release">版本</th>
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr
              key={item.event_id}
              tabIndex={0}
              aria-selected={item.event_id === selectedId}
              className={[
                item.level === "error" ? "row-error" : "",
                item.event_id === selectedId ? "is-selected" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              onClick={() => onSelect(item)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault()
                  onSelect(item)
                }
              }}
            >
              <td className="col-time">
                <time
                  dateTime={new Date(item.received_at).toISOString()}
                  title={`接收于 ${formatFull(item.received_at)}(本地)`}
                >
                  {(() => {
                    const t = formatTimeParts(item.received_at)
                    return (
                      <>
                        <span className="t-date">{t.date}</span>{" "}
                        <span className="t-clock">{t.clock}</span>
                        <span className="t-ms">{t.millis}</span>
                      </>
                    )
                  })()}
                </time>
              </td>
              <td className="col-level">
                <LevelBadge level={item.level} />
              </td>
              <td className="col-message">
                <span className="msg" title={item.message}>
                  {item.message}
                </span>
              </td>
              <td className="col-user">
                {item.user_id ? (
                  <span className="mono" title={item.user_id}>
                    {item.user_id}
                  </span>
                ) : (
                  <span className="dash">—</span>
                )}
              </td>
              <td className="col-platform">
                <span className="platform-tag">
                  {platformLabel(item.platform)}
                </span>
              </td>
              <td className="col-release">
                {item.release ? (
                  <span className="mono" title={item.release}>
                    {item.release}
                  </span>
                ) : (
                  <span className="dash">—</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}