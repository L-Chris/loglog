import { useEffect, useRef, useState } from "react"
import type { LogItem } from "../types"
import { formatFull, formatSkew, platformLabel } from "../format"
import { LevelBadge } from "./LevelBadge"

function CopyButton({ text, label }: { text: string; label: string }) {
  const [state, setState] = useState<"idle" | "done" | "fail">("idle")
  const timer = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(timer.current), [])
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text)
      setState("done")
    } catch {
      setState("fail")
    }
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => setState("idle"), 1500)
  }
  return (
    <button
      type="button"
      className="copy-btn"
      onClick={copy}
      aria-label={`复制${label}`}
    >
      {state === "done" ? "已复制" : state === "fail" ? "复制失败" : "复制"}
    </button>
  )
}

interface Props {
  item: LogItem
  onClose: () => void
  onViewSession: (item: LogItem) => void
}

export function DetailDrawer({ item, onClose, onViewSession }: Props) {
  const closeRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    closeRef.current?.focus()
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose()
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [onClose])

  const contextEntries = Object.entries(item.context ?? {})

  return (
    <>
      <div className="drawer-overlay" onClick={onClose} aria-hidden="true" />
      <aside className="drawer" role="dialog" aria-modal="true" aria-label="事件详情">
        <header className="drawer-head">
          <LevelBadge level={item.level} />
          <h2>事件详情</h2>
          <button
            type="button"
            ref={closeRef}
            className="icon-btn"
            onClick={onClose}
            aria-label="关闭详情"
          >
            ×
          </button>
        </header>
        <div className="drawer-body">
          <p className="drawer-message">{item.message}</p>
          <dl className="meta">
            <dt>发生时间</dt>
            <dd title={item.timestamp}>{formatFull(Date.parse(item.timestamp))}</dd>
            <dt>接收时间</dt>
            <dd>{formatFull(item.received_at)}</dd>
            <dt>时间偏差</dt>
            <dd>
              {formatSkew(item.received_at, item.timestamp)}
              <span className="meta-hint">接收 − 发生</span>
            </dd>
            <dt>事件 ID</dt>
            <dd>
              <span className="mono wrap">{item.event_id}</span>
              <CopyButton text={item.event_id} label="事件 ID" />
            </dd>
            <dt>会话 ID</dt>
            <dd>
              {item.session_id ? (
                <>
                  <span className="mono wrap">{item.session_id}</span>
                  <CopyButton text={item.session_id} label="会话 ID" />
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => onViewSession(item)}
                  >
                    查看会话
                  </button>
                </>
              ) : (
                <span className="dash">—</span>
              )}
            </dd>
            <dt>用户 ID</dt>
            <dd>
              {item.user_id ? (
                <span className="mono wrap">{item.user_id}</span>
              ) : (
                <span className="dash">—</span>
              )}
            </dd>
            <dt>项目</dt>
            <dd>{item.project_id}</dd>
            <dt>环境</dt>
            <dd>{item.environment}</dd>
            <dt>平台</dt>
            <dd>{platformLabel(item.platform)}</dd>
            <dt>版本</dt>
            <dd>
              {item.release ? (
                <span className="mono">{item.release}</span>
              ) : (
                <span className="dash">—</span>
              )}
            </dd>
          </dl>
          <h3 className="ctx-title">上下文</h3>
          {contextEntries.length > 0 ? (
            <table className="ctx-table">
              <tbody>
                {contextEntries.map(([key, value]) => (
                  <tr key={key}>
                    <th scope="row">{key}</th>
                    <td>
                      {key === "stack" ||
                      (typeof value === "string" && value.includes("\n")) ? (
                        <pre className="ctx-pre">{String(value)}</pre>
                      ) : (
                        <span
                          className={
                            typeof value === "string" ? "" : `ctx-${typeof value}`
                          }
                        >
                          {String(value)}
                        </span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <p className="muted">无上下文</p>
          )}
        </div>
      </aside>
    </>
  )
}