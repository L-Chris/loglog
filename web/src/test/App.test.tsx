import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import App from "../App"
import type { LogItem } from "../types"
import { DAY } from "../types"

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  })
}

function makeItem(overrides: Partial<LogItem> = {}): LogItem {
  return {
    event_id: "3477d89e-2877-4f23-ac52-d8b1dca62bc4",
    timestamp: "2026-12-30T10:00:00.000Z",
    received_at: Date.parse("2026-12-30T10:00:00.050Z"),
    level: "info",
    message: "开始保存草稿",
    user_id: "u_42",
    session_id: "s_71",
    context: { action: "draft.save" },
    project_id: "demo",
    platform: "web",
    environment: "production",
    release: "1.0.0",
    ...overrides,
  }
}

type FetchMock = ReturnType<
  typeof vi.fn<(input: RequestInfo | URL, init?: RequestInit) => Promise<Response>>
>

let fetchMock: FetchMock

function logCalls(): URLSearchParams[] {
  return fetchMock.mock.calls
    .map((call) => String(call[0]))
    .filter((url) => url.startsWith("/api/logs"))
    .map((url) => new URL(url, "http://localhost").searchParams)
}

function lastLogParams(): URLSearchParams {
  const calls = logCalls()
  expect(calls.length).toBeGreaterThan(0)
  return calls[calls.length - 1]
}

function setupApi(options: {
  projects?: Array<{ id: string; name: string }>
  logs?: (params: URLSearchParams, callIndex: number) => Response | Promise<Response>
}) {
  const projects = options.projects ?? [{ id: "demo", name: "Demo" }]
  let logIndex = 0
  fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input)
    if (url.startsWith("/api/projects")) return json({ projects })
    if (url.startsWith("/api/logs")) {
      const params = new URL(url, "http://localhost").searchParams
      const handler =
        options.logs ?? (() => json({ items: [], next_cursor: null }))
      return handler(params, logIndex++)
    }
    throw new Error(`未预期的请求: ${url}`)
  })
  vi.stubGlobal("fetch", fetchMock)
}

beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn())
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

describe("首屏与默认查询", () => {
  it("加载项目,自动选中首个项目并按最近 24 小时查询", async () => {
    setupApi({})
    render(<App />)
    await screen.findByText("当前条件下没有日志")
    expect(screen.getByLabelText("项目")).toHaveValue("demo")
    const params = lastLogParams()
    const now = Date.now()
    expect(params.get("project_id")).toBe("demo")
    expect(Math.abs(Number(params.get("to")) - now)).toBeLessThan(5000)
    expect(Math.abs(Number(params.get("from")) - (now - DAY))).toBeLessThan(5000)
    for (const key of ["environment", "level", "user_id", "session_id", "q", "cursor"]) {
      expect(params.has(key)).toBe(false)
    }
  })

  it("没有项目时提示由部署配置维护", async () => {
    setupApi({ projects: [] })
    render(<App />)
    await screen.findByText(/尚未配置任何项目/)
    expect(logCalls()).toHaveLength(0)
  })

  it("项目接口失败显示错误并可重试", async () => {
    let calls = 0
    fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input)
      if (url.startsWith("/api/projects")) {
        calls += 1
        if (calls === 1) return json({ error: "服务不可用" }, 503)
        return json({ projects: [{ id: "demo", name: "Demo" }] })
      }
      return json({ items: [], next_cursor: null })
    })
    vi.stubGlobal("fetch", fetchMock)
    render(<App />)
    await screen.findByRole("alert")
    expect(screen.getByText("服务不可用")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "重试" }))
    await screen.findByText("当前条件下没有日志")
  })
})

describe("列表与详情", () => {
  it("渲染列表字段,HTML 消息只作为纯文本显示", async () => {
    const evil = '<img src=x onerror=alert(1)>保存失败'
    setupApi({
      logs: () => json({ items: [makeItem({ message: evil })], next_cursor: null }),
    })
    render(<App />)
    const cell = await screen.findByText(evil)
    expect(cell.textContent).toBe(evil)
    expect(document.querySelector("img[src='x']")).toBeNull()
    const table = within(screen.getByRole("table"))
    expect(table.getByText("INFO")).toBeInTheDocument()
    expect(table.getByText("u_42")).toBeInTheDocument()
    expect(table.getByText("Web")).toBeInTheDocument()
    expect(table.getByText("1.0.0")).toBeInTheDocument()
    expect(table.getByText("18:00:00")).toBeInTheDocument()
    expect(table.getByText("12-30")).toBeInTheDocument()
  })

  it("点击行打开抽屉,显示双时间、偏差、上下文;Esc 关闭", async () => {
    setupApi({
      logs: () =>
        json({
          items: [
            makeItem({
              context: { action: "draft.save", elapsed_ms: 3021, retryable: true },
            }),
          ],
          next_cursor: null,
        }),
    })
    render(<App />)
    fireEvent.click(await screen.findByText("开始保存草稿"))
    const drawer = await screen.findByRole("dialog", { name: "事件详情" })
    expect(drawer).toHaveTextContent("3477d89e-2877-4f23-ac52-d8b1dca62bc4")
    expect(drawer).toHaveTextContent("发生时间")
    expect(drawer).toHaveTextContent("2026-12-30 18:00:00.000")
    expect(drawer).toHaveTextContent("2026-12-30 18:00:00.050")
    expect(drawer).toHaveTextContent("+50 ms")
    expect(drawer).toHaveTextContent("action")
    expect(drawer).toHaveTextContent("draft.save")
    expect(drawer).toHaveTextContent("3021")
    expect(drawer).toHaveTextContent("true")
    fireEvent.keyDown(window, { key: "Escape" })
    expect(screen.queryByRole("dialog")).toBeNull()
  })

  it("上下文中的 HTML 同样不渲染", async () => {
    setupApi({
      logs: () =>
        json({
          items: [makeItem({ context: { note: "<b>加粗</b>" } })],
          next_cursor: null,
        }),
    })
    render(<App />)
    fireEvent.click(await screen.findByText("开始保存草稿"))
    const drawer = await screen.findByRole("dialog")
    expect(drawer).toHaveTextContent("<b>加粗</b>")
    expect(drawer.querySelector("b")).toBeNull()
  })

  it("复制事件 ID 调用剪贴板并反馈", async () => {
    const writeText = vi.fn(async () => undefined)
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    })
    setupApi({ logs: () => json({ items: [makeItem()], next_cursor: null }) })
    render(<App />)
    fireEvent.click(await screen.findByText("开始保存草稿"))
    fireEvent.click(await screen.findByRole("button", { name: "复制事件 ID" }))
    await screen.findByText("已复制")
    expect(writeText).toHaveBeenCalledWith(
      "3477d89e-2877-4f23-ac52-d8b1dca62bc4",
    )
  })
})

describe("会话检索", () => {
  it("查看会话保留项目、环境、时间范围,清除其他过滤", async () => {
    setupApi({ logs: () => json({ items: [makeItem()], next_cursor: null }) })
    render(<App />)
    await screen.findByText("开始保存草稿")

    fireEvent.change(screen.getByLabelText("环境"), {
      target: { value: "production" },
    })
    fireEvent.change(screen.getByLabelText("用户 ID"), {
      target: { value: "u_42" },
    })
    fireEvent.change(screen.getByLabelText("级别"), {
      target: { value: "error" },
    })
    fireEvent.change(screen.getByLabelText("消息关键词"), {
      target: { value: "保存" },
    })
    fireEvent.click(screen.getByRole("button", { name: "查询" }))
    await waitFor(() => {
      const p = lastLogParams()
      expect(p.get("user_id")).toBe("u_42")
      expect(p.get("level")).toBe("error")
      expect(p.get("q")).toBe("保存")
      expect(p.get("environment")).toBe("production")
    })
    const before = lastLogParams()

    fireEvent.click(screen.getByText("开始保存草稿"))
    fireEvent.click(await screen.findByRole("button", { name: "查看会话" }))

    await waitFor(() => {
      const p = lastLogParams()
      expect(p.get("session_id")).toBe("s_71")
      expect(p.get("project_id")).toBe("demo")
      expect(p.get("environment")).toBe("production")
      expect(p.has("user_id")).toBe(false)
      expect(p.has("level")).toBe(false)
      expect(p.has("q")).toBe(false)
      expect(Math.abs(Number(p.get("from")) - Number(before.get("from")))).toBeLessThan(5000)
      expect(Math.abs(Number(p.get("to")) - Number(before.get("to")))).toBeLessThan(5000)
    })
    expect(screen.getByText("正在查看会话", { exact: false })).toBeInTheDocument()
    expect(screen.queryByRole("dialog")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "退出会话视图" }))
    await waitFor(() => {
      expect(lastLogParams().has("session_id")).toBe(false)
    })
  })
})

describe("筛选与时间范围", () => {
  it("自定义区间按本地时间解析为 UTC 毫秒", async () => {
    setupApi({})
    render(<App />)
    await screen.findByText("当前条件下没有日志")
    fireEvent.change(screen.getByLabelText("时间范围"), {
      target: { value: "custom" },
    })
    fireEvent.change(screen.getByLabelText("起始时间"), {
      target: { value: "2026-12-29T00:00:00" },
    })
    fireEvent.change(screen.getByLabelText("结束时间"), {
      target: { value: "2026-12-30T00:00:00" },
    })
    fireEvent.click(screen.getByRole("button", { name: "查询" }))
    await waitFor(() => {
      const p = lastLogParams()
      expect(p.get("from")).toBe(String(new Date("2026-12-29T00:00:00").getTime()))
      expect(p.get("to")).toBe(String(new Date("2026-12-30T00:00:00").getTime()))
    })
  })

  it("重置恢复默认最近 24 小时并清除过滤", async () => {
    setupApi({})
    render(<App />)
    await screen.findByText("当前条件下没有日志")
    fireEvent.change(screen.getByLabelText("用户 ID"), {
      target: { value: "u_42" },
    })
    fireEvent.click(screen.getByRole("button", { name: "查询" }))
    await waitFor(() => expect(lastLogParams().get("user_id")).toBe("u_42"))
    fireEvent.click(screen.getByRole("button", { name: "重置" }))
    await waitFor(() => {
      const p = lastLogParams()
      expect(p.has("user_id")).toBe(false)
      expect(Math.abs(Number(p.get("from")) - (Date.now() - DAY))).toBeLessThan(5000)
    })
    expect(screen.getByLabelText("用户 ID")).toHaveValue("")
  })

  it("切换项目重新查询并回到第一页", async () => {
    setupApi({
      projects: [
        { id: "demo", name: "Demo" },
        { id: "second", name: "Second App" },
      ],
      logs: () =>
        json({ items: [makeItem()], next_cursor: "c1" }),
    })
    render(<App />)
    await screen.findByText("开始保存草稿")
    fireEvent.click(screen.getByRole("button", { name: "下一页" }))
    await waitFor(() => expect(lastLogParams().get("cursor")).toBe("c1"))
    fireEvent.change(screen.getByLabelText("项目"), {
      target: { value: "second" },
    })
    await waitFor(() => {
      const p = lastLogParams()
      expect(p.get("project_id")).toBe("second")
      expect(p.has("cursor")).toBe(false)
    })
    expect(screen.getByText("第 1 页 · 本页 1 条")).toBeInTheDocument()
  })
})

describe("分页", () => {
  it("下一页携带游标,上一页返回,末页禁用下一页", async () => {
    const item1 = makeItem()
    const item2 = makeItem({
      event_id: "9f2ad8aa-8584-47fd-97cd-a215db429e02",
      message: "保存草稿超时",
      level: "error",
    })
    setupApi({
      logs: (params) =>
        params.get("cursor") === "c1"
          ? json({ items: [item2], next_cursor: null })
          : json({ items: [item1], next_cursor: "c1" }),
    })
    render(<App />)
    await screen.findByText("开始保存草稿")
    expect(screen.getByRole("button", { name: "上一页" })).toBeDisabled()

    fireEvent.click(screen.getByRole("button", { name: "下一页" }))
    await screen.findByText("保存草稿超时")
    expect(lastLogParams().get("cursor")).toBe("c1")
    expect(screen.getByText("第 2 页 · 本页 1 条")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "下一页" })).toBeDisabled()

    fireEvent.click(screen.getByRole("button", { name: "上一页" }))
    await screen.findByText("开始保存草稿")
    expect(lastLogParams().has("cursor")).toBe(false)
    expect(screen.getByText("第 1 页 · 本页 1 条")).toBeInTheDocument()
  })
})

describe("错误与加载", () => {
  it("日志接口错误显示服务端信息,重试后恢复", async () => {
    setupApi({
      logs: (_params, index) =>
        index === 0
          ? json({ error: "内部错误" }, 500)
          : json({ items: [], next_cursor: null }),
    })
    render(<App />)
    await screen.findByRole("alert")
    expect(screen.getByText("内部错误")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "重试" }))
    await screen.findByText("当前条件下没有日志")
  })

  it("401 提示浏览器 Basic 认证", async () => {
    setupApi({ logs: () => json({ error: "unauthorized" }, 401) })
    render(<App />)
    await screen.findByRole("alert")
    expect(screen.getByText(/Basic/)).toBeInTheDocument()
  })

  it("加载中显示骨架屏", async () => {
    let resolveLogs!: (res: Response) => void
    const pending = new Promise<Response>((resolve) => {
      resolveLogs = resolve
    })
    setupApi({ logs: () => pending })
    render(<App />)
    await screen.findByRole("status", { name: "正在加载日志" })
    resolveLogs(json({ items: [], next_cursor: null }))
    await screen.findByText("当前条件下没有日志")
  })
})