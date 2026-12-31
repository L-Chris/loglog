import { describe, expect, it, vi } from "vitest"
import { ApiError, buildLogsParams, fetchLogs, fetchProjects } from "../api"

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  })
}

describe("buildLogsParams", () => {
  it("必传 project_id 与整数毫秒 from/to,省略空的可选项", () => {
    const params = buildLogsParams({
      project_id: "demo",
      from: 1767070800000.4,
      to: 1767157200000.6,
      environment: "",
      level: "",
      user_id: "  ",
      session_id: undefined,
      q: "",
      cursor: null,
    })
    expect(params.get("project_id")).toBe("demo")
    expect(params.get("from")).toBe("1767070800000")
    expect(params.get("to")).toBe("1767157200001")
    for (const key of ["environment", "level", "user_id", "session_id", "q", "cursor"]) {
      expect(params.has(key)).toBe(false)
    }
  })

  it("传递并修剪全部可选参数", () => {
    const params = buildLogsParams({
      project_id: "demo",
      from: 1,
      to: 2,
      environment: " production ",
      level: "error",
      user_id: " u_42 ",
      session_id: "s_71",
      q: "保存",
      cursor: "c1",
    })
    expect(params.get("environment")).toBe("production")
    expect(params.get("level")).toBe("error")
    expect(params.get("user_id")).toBe("u_42")
    expect(params.get("session_id")).toBe("s_71")
    expect(params.get("q")).toBe("保存")
    expect(params.get("cursor")).toBe("c1")
  })
})

describe("fetchProjects", () => {
  it("解析项目列表", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => json({ projects: [{ id: "demo", name: "Demo" }] })),
    )
    await expect(fetchProjects()).resolves.toEqual([
      { id: "demo", name: "Demo" },
    ])
  })

  it("响应缺少 projects 数组时报格式错误", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => json({ nope: 1 })))
    await expect(fetchProjects()).rejects.toThrow("项目列表响应格式不正确")
  })
})

describe("fetchLogs", () => {
  const query = { project_id: "demo", from: 1, to: 2 }

  it("解析 items 与 next_cursor", async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL) =>
      json({ items: [{ event_id: "e1" }], next_cursor: "c1" }),
    )
    vi.stubGlobal("fetch", fetchMock)
    const page = await fetchLogs(query)
    expect(page.items).toHaveLength(1)
    expect(page.next_cursor).toBe("c1")
    expect(String(fetchMock.mock.calls[0][0])).toBe(
      "/api/logs?project_id=demo&from=1&to=2",
    )
  })

  it("空字符串或缺失的 next_cursor 归一为 null", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => json({ items: [], next_cursor: "" })))
    await expect(fetchLogs(query)).resolves.toMatchObject({ next_cursor: null })
    vi.stubGlobal("fetch", vi.fn(async () => json({ items: [] })))
    await expect(fetchLogs(query)).resolves.toMatchObject({ next_cursor: null })
  })

  it("items 不是数组时报格式错误", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => json({ items: null })))
    await expect(fetchLogs(query)).rejects.toThrow("日志响应格式不正确")
  })

  it("透出服务端 error 字段", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => json({ error: "project_id 不存在" }, 400)),
    )
    await expect(fetchLogs(query)).rejects.toThrow("project_id 不存在")
  })

  it("401 提示使用浏览器 Basic 认证", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => json({ error: "unauthorized" }, 401)))
    const err = await fetchLogs(query).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect((err as ApiError).message).toContain("Basic")
    expect((err as ApiError).status).toBe(401)
  })

  it("非 JSON 错误体回退到状态码描述", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response("oops", { status: 500 })),
    )
    await expect(fetchLogs(query)).rejects.toThrow("HTTP 500")
  })

  it("网络失败给出可读错误", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new TypeError("Failed to fetch")
      }),
    )
    await expect(fetchLogs(query)).rejects.toThrow("无法连接日志服务")
  })
})