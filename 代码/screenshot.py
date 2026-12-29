# -*- coding: utf-8 -*-
"""
用真实浏览器（Playwright + 本机 Chrome）登录教务系统：
  1. 打开首页 -> 填写账号/密码 -> 点击「登 录」
  2. 弹出「请输入验证码」：验证码是前端 canvas 随机生成的，直接从 Vue 组件实例读取其明文
  3. 登录成功进入「管理首页」，截图保存
  4. 再打开「学期课表查询」「周课表查询」页面截图，直观验证课表可获取

用法：
    python screenshot.py                # 无头模式，输出到 项目根目录/输出
    python screenshot.py --headed       # 显示浏览器窗口
"""
from __future__ import annotations

import argparse
import io
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", errors="replace")

from playwright.sync_api import sync_playwright, TimeoutError as PWTimeout  # noqa: E402
from jw_api import GROUP_TERM_SCHEDULE, GROUP_WEEK_SCHEDULE, PAGE_DEFAULT, load_config  # noqa: E402


def log(*a):
    print(*a, flush=True)


def main() -> int:
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser(description="浏览器登录并截图首页/课表页")
    ap.add_argument("--config", default=os.path.join(here, "config.json"))
    ap.add_argument("--account", default=None)
    ap.add_argument("--password", default=None)
    ap.add_argument("--outdir", default=os.path.join(os.path.dirname(here), "输出"))
    ap.add_argument("--headed", action="store_true", help="显示浏览器窗口")
    ap.add_argument("--channel", default="chrome", help="chrome / msedge / chromium")
    ap.add_argument("--skip-schedule-pages", action="store_true")
    args = ap.parse_args()

    cfg = load_config(args.config)
    base = cfg["base_url"].rstrip("/")
    account = args.account or cfg["account"]
    password = args.password or cfg["password"]
    os.makedirs(args.outdir, exist_ok=True)
    results = {}

    with sync_playwright() as p:
        launch_kwargs = {
            "headless": not args.headed,
            "args": ["--ignore-certificate-errors", "--no-sandbox", "--disable-dev-shm-usage"],
        }
        try:
            browser = p.chromium.launch(channel=args.channel, **launch_kwargs)
        except Exception as exc:
            log(f"启动 {args.channel} 失败（{exc}），回退到 Playwright 自带 Chromium")
            browser = p.chromium.launch(**launch_kwargs)

        ctx = browser.new_context(
            viewport={"width": 1600, "height": 900},
            device_scale_factor=1,
            ignore_https_errors=True,
            locale="zh-CN",
        )
        page = ctx.new_page()
        page.set_default_timeout(30000)

        # ---------- 1. 打开登录页
        log("1) 打开登录页:", base)
        page.goto(base + "/", wait_until="domcontentloaded", timeout=60000)
        page.wait_for_selector('input[placeholder="用户账号"]', timeout=30000)
        page.wait_for_timeout(1200)

        # ---------- 2. 填写账号密码并点击登录
        page.fill('input[placeholder="用户账号"]', account)
        page.fill('input[placeholder="登录密码"]', password)
        log("2) 已填写账号密码，点击「登 录」")
        page.locator("button", has_text="登 录").first.click()

        # ---------- 3. 验证码弹窗：从 Vue 实例读取 canvas 验证码明文
        modal_input = page.locator(".ivu-modal input").first
        modal_input.wait_for(state="visible", timeout=10000)
        page.wait_for_timeout(300)
        captcha = page.evaluate(
            """() => {
                const el = document.querySelector('#loginContainer');
                if (el && el.__vue__ && el.__vue__.code) return el.__vue__.code;
                const root = document.querySelector('#app');
                const walk = (vm) => {
                    if (!vm) return null;
                    if (typeof vm.code === 'string' && vm.code.length === 4 && typeof vm.doLogin === 'function') return vm.code;
                    for (const c of (vm.$children || [])) { const r = walk(c); if (r) return r; }
                    return null;
                };
                return walk(root && root.__vue__);
            }"""
        )
        if not captcha:
            log("   未能读取验证码明文，截图 login_modal.png 供排查")
            page.screenshot(path=os.path.join(args.outdir, "login_modal.png"))
            return 3
        log("3) 验证码弹窗出现，读取到验证码:", captcha)
        modal_input.fill(captcha)
        auth_info = {}
        try:
            with page.expect_response(lambda r: "/api/userInfo/auth" in r.url, timeout=20000) as resp_info:
                page.locator(".ivu-modal .ivu-btn-primary").first.click()
            auth_info = resp_info.value.json()
        except PWTimeout:
            log("   未捕获到 /api/userInfo/auth 响应")
            page.locator(".ivu-modal .ivu-btn-primary").first.click()

        # ---------- 4. 等待进入首页（URL 变化）
        try:
            page.wait_for_url(lambda u: "/login" not in u and u.rstrip("/") != base, timeout=30000)
        except PWTimeout:
            log("   登录后 URL 未变化:", page.url)
        log("   登录后 URL:", page.url)
        log("   登录接口返回:", (auth_info.get("data") or {}).get("userInfo"))
        try:
            page.wait_for_load_state("domcontentloaded", timeout=15000)
        except PWTimeout:
            pass
        # 等待首页异步数据加载并渲染（站点有长轮询 /api/ws，不能用 networkidle）
        try:
            page.wait_for_selector("text=课表查询", timeout=30000)
        except PWTimeout:
            log("   首页未出现菜单「课表查询」")
        page.wait_for_timeout(5000)

        home_full = os.path.join(args.outdir, "首页截图.png")
        page.screenshot(path=home_full, full_page=True)
        results["home"] = home_full
        log("4) 首页截图完成:", home_full)
        log("   首页标题:", page.title(), "| 页面文本片段:", " / ".join(
            [t.strip() for t in page.locator("body").inner_text().splitlines() if t.strip()][:12]))

        # ---------- 5. 学期课表查询 / 周课表查询 页面截图
        if not args.skip_schedule_pages:
            # 课表网格较宽较高，放大视口以截全 7 天 × 5 大节
            page.set_viewport_size({"width": 2000, "height": 2300})
            page.wait_for_timeout(1000)
            for name, gid, fname, expect in [
                ("学期课表查询", GROUP_TERM_SCHEDULE, "学期课表查询截图.png", "医学统计学"),
                ("周课表查询", GROUP_WEEK_SCHEDULE, "周课表查询截图.png", "英语"),
            ]:
                url = f"{base}/{gid}/{PAGE_DEFAULT}"
                ok = False
                for attempt in range(1, 4):
                    log(f"5) 打开「{name}」页面（第 {attempt} 次）:", url)
                    page.goto(url, wait_until="domcontentloaded", timeout=60000)
                    try:
                        page.wait_for_selector(f"text={expect}", timeout=15000)
                        ok = True
                        break
                    except PWTimeout:
                        log("   课表尚未渲染出来，稍后重试")
                        page.wait_for_timeout(2500)
                if ok:
                    page.wait_for_timeout(3500)
                else:
                    log(f"   页面上未找到文本「{expect}」")
                out = os.path.join(args.outdir, fname)
                page.screenshot(path=out, full_page=True)
                results[name] = out
                body = page.locator("body").inner_text()
                log(f"   截图完成: {out} | 页面包含「{expect}」: {expect in body}")

        browser.close()

    for k, v in results.items():
        log(f"   - {k}: {v}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
