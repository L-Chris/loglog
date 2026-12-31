import { describe, expect, it } from "vitest"
import {
  formatClock,
  formatFull,
  formatSkew,
  formatTableTime,
  formatTimeParts,
  fromDatetimeLocal,
  platformLabel,
  toDatetimeLocal,
} from "../format"
import { defaultFilters, resolveRange, DAY } from "../types"

// 测试进程 TZ 固定为 Asia/Shanghai(UTC+8),见 vite.config.ts。
const T = Date.parse("2026-12-30T10:00:03.021Z")

describe("时间格式化(本地时区 UTC+8)", () => {
  it("formatFull 带毫秒", () => {
    expect(formatFull(T)).toBe("2026-12-30 18:00:03.021")
  })

  it("formatTableTime 紧凑形式", () => {
    expect(formatTableTime(T)).toBe("12-30 18:00:03.021")
  })

  it("formatTimeParts 分段供窄屏重排", () => {
    expect(formatTimeParts(T)).toEqual({
      date: "12-30",
      clock: "18:00:03",
      millis: ".021",
    })
  })

  it("formatClock 只显示时分秒", () => {
    expect(formatClock(T)).toBe("18:00:03")
  })
})

describe("formatSkew", () => {
  it("正偏差小于 1 秒显示毫秒", () => {
    expect(formatSkew(T + 50, "2026-12-30T10:00:03.021Z")).toBe("+50 ms")
  })

  it("负偏差超过 1 秒显示秒,保留三位小数", () => {
    expect(formatSkew(T - 1200, "2026-12-30T10:00:03.021Z")).toBe("-1.200 s")
  })

  it("零偏差", () => {
    expect(formatSkew(T, "2026-12-30T10:00:03.021Z")).toBe("0 ms")
  })

  it("非法时间戳显示占位符", () => {
    expect(formatSkew(T, "not-a-date")).toBe("—")
  })
})

describe("datetime-local 转换", () => {
  it("毫秒转输入值再解析回同一秒", () => {
    const value = toDatetimeLocal(T)
    expect(value).toBe("2026-12-30T18:00:03")
    expect(fromDatetimeLocal(value)).toBe(T - 21)
  })

  it("空值与非法值返回 null", () => {
    expect(fromDatetimeLocal("")).toBeNull()
    expect(fromDatetimeLocal("abc")).toBeNull()
  })
})

describe("resolveRange", () => {
  it("预设按当前时刻滚动", () => {
    const now = 1_767_100_000_000
    expect(resolveRange({ kind: "preset", ms: DAY }, now)).toEqual({
      from: now - DAY,
      to: now,
    })
  })

  it("自定义区间原样返回", () => {
    expect(resolveRange({ kind: "custom", from: 10, to: 20 }, 999)).toEqual({
      from: 10,
      to: 20,
    })
  })

  it("默认筛选为最近 24 小时且无过滤", () => {
    const f = defaultFilters()
    expect(f.range).toEqual({ kind: "preset", ms: DAY })
    expect(f.level).toBe("")
    expect(f.user_id).toBe("")
  })
})

describe("platformLabel", () => {
  it("web/rust 显示名", () => {
    expect(platformLabel("web")).toBe("Web")
    expect(platformLabel("rust")).toBe("Rust")
  })
})