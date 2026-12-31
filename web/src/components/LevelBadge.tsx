import type { Level } from "../types"

const LEVEL_TITLE: Record<Level, string> = {
  debug: "调试",
  info: "信息",
  warn: "警告",
  error: "错误",
}

export function LevelBadge({ level }: { level: Level }) {
  return (
    <span className={`lv lv-${level}`} title={LEVEL_TITLE[level] ?? level}>
      {level.toUpperCase()}
    </span>
  )
}