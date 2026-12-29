# -*- coding: utf-8 -*-
"""
一键执行：
  1) screenshot.py  浏览器登录 + 首页/课表页截图
  2) get_schedule.py 调用接口抓取课表并导出 JSON/CSV/Excel

用法：
    python run_all.py
    python run_all.py --headed        # 截图时显示浏览器窗口
"""
from __future__ import annotations

import io
import os
import subprocess
import sys

sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")


def run(script: str, extra=None) -> int:
    here = os.path.dirname(os.path.abspath(__file__))
    cmd = [sys.executable, "-X", "utf8", os.path.join(here, script)] + (extra or [])
    print("\n>>>", " ".join(cmd), flush=True)
    return subprocess.call(cmd, cwd=here)


def main() -> int:
    headed = "--headed" in sys.argv
    rc1 = run("screenshot.py", ["--headed"] if headed else [])
    rc2 = run("get_schedule.py")
    print("\n==== 完成 ====")
    print("截图流程退出码:", rc1, "| 课表获取退出码:", rc2)
    return 0 if (rc1 == 0 and rc2 == 0) else 1


if __name__ == "__main__":
    sys.exit(main())
