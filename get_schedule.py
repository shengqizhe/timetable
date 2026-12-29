# -*- coding: utf-8 -*-
"""
登录教务系统并验证能否获取课表：抓取「学期课表查询」与「周课表查询」数据，
导出 JSON / CSV / Excel，并在终端打印校验摘要。

用法：
    python get_schedule.py                 # 使用 config.json 中的账号，输出到 ./输出
    python get_schedule.py --week 8        # 指定周次
    python get_schedule.py --outdir D:\\xx  # 指定输出目录
"""
from __future__ import annotations

import argparse
import io
import os
import sys
from datetime import datetime

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", errors="replace")

from export_schedule import export_all, merge_entries, compress_weeks, WEEKDAYS  # noqa: E402
from jw_api import JWClient, JWError, load_config  # noqa: E402


def main() -> int:
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser(description="教务系统课表获取与验证")
    ap.add_argument("--config", default=os.path.join(here, "config.json"))
    ap.add_argument("--account", default=None)
    ap.add_argument("--password", default=None)
    ap.add_argument("--term", default=None, help="学期 term_id，默认取 default_flg=1 的学期")
    ap.add_argument("--week", type=int, default=None, help="周次，默认按当天日期查当前教学周")
    ap.add_argument("--date", default=None, help="用于判定当前周的日期 YYYY/M/D，默认今天")
    ap.add_argument("--outdir", default=os.path.join(here, "输出"))
    args = ap.parse_args()

    cfg = load_config(args.config)
    account = args.account or cfg["account"]
    password = args.password or cfg["password"]
    if not account or not password:
        print("缺少账号或密码：请在 config.json 配置，或使用 --account/--password")
        return 2

    print("=" * 70)
    print("1) 登录教务系统")
    client = JWClient(cfg["base_url"])
    try:
        client.login(account, password)
    except JWError as exc:
        print("   登录失败:", exc)
        return 2
    u = client.user_info
    print(f"   成功：{u.get('userName')}  学号={account}  内部userId={client.uid}")
    print(f"   上次登录时间：{u.get('lastLoginDate')}")
    site = client.get_site_info()
    print(f"   站点：{site.get('siteName')}（{site.get('siteEngName')}）")

    print("=" * 70)
    print("2) 读取菜单，确认课表入口")
    menu = client.menu()
    for m in menu:
        kids = m.get("childMenuList") or []
        if m.get("menuName") == "课表查询" or kids:
            print("   -", m.get("menuName"), "->", [k.get("menuName") for k in kids])
    kb = next((m for m in menu if m.get("menuName") == "课表查询"), None)
    if not kb or not kb.get("childMenuList"):
        print("   未找到「课表查询」菜单")
        return 1

    print("=" * 70)
    print("3) 获取学期与当前周")
    terms = client.get_terms()
    if not terms:
        print("   未获取到学期列表")
        return 1
    term = None
    if args.term:
        term = next((t for t in terms if str(t.get("term_id")) == str(args.term)), None)
    if term is None:
        term = next((t for t in terms if str(t.get("default_flg")) == "1"), terms[0])
    term_id = term["term_id"]
    print(f"   学期：{term_id} {term.get('term_name')}  （{str(term.get('start_date'))[:10]} ~ {str(term.get('end_date'))[:10]}）")

    weeks = client.get_term_weeks(term_id)
    week_num = args.week
    if week_num is None:
        cur = client.get_current_week(term_id, args.date)
        if cur and cur.get("week_num"):
            week_num = int(cur["week_num"])
            print(f"   按日期 {cur.get('date', '')[:10]} 判定当前为第 {week_num} 周")
        else:
            week_num = 1
            print("   未能按日期判定当前周，回退为第 1 周")
    else:
        print(f"   指定周次：第 {week_num} 周")
    print(f"   学期共 {len(weeks)} 周")

    print("=" * 70)
    print("4) 拉取课表数据（POST /api/process/execute）")
    rows = client.get_term_schedule(term_id)
    entries = merge_entries(rows)
    courses = sorted({r.get("course_name") for r in rows if r.get("course_name")})
    print(f"   [学期课表查询] 数据源 studentTermCourseTable：返回 {len(rows)} 条记录，"
          f"合并同课程多周后 {len(entries)} 个条目，{len(courses)} 门课程")
    week_rows = client.get_week_schedule(term_id, week_num)
    print(f"   [周课表查询]   数据源 studentDayCourseTable：第 {week_num} 周返回 {len(week_rows)} 条记录")
    week_exams = client.get_week_exams(term_id, week_num)
    print(f"   [周课表查询]   数据源 studentWeekExamTable：第 {week_num} 周返回 {len(week_exams)} 场考试")

    try:
        student = client.get_student_class_info()
    except JWError as exc:
        student = None
        print("   （学生班级信息获取失败，忽略）", exc)

    print("=" * 70)
    print("5) 课表内容抽样")
    if not rows:
        print("   课表为空！")
        return 1
    print("   课程列表：" + "、".join(courses))
    print("   周次分布：" + compress_weeks([r.get("week_num") for r in rows if r.get("week_num")]))
    print("   前 8 条记录：")
    for r in sorted(rows, key=lambda x: (int(x.get("week_num") or 0), int(x.get("day") or 0), int(x.get("section") or 0)))[:8]:
        wd = WEEKDAYS[int(r["day"]) - 1] if r.get("day") else ""
        print(f"     第{r.get('week_num'):>2}周 {wd} 第{r.get('section')}大节  {r.get('course_name')}  @{r.get('room_name') or '无需教室'}")
    if week_rows:
        print(f"   第 {week_num} 周课程：")
        seen = set()
        for e in entries:
            if week_num in e["weeks"] and e.get("course_name") not in seen:
                seen.add(e.get("course_name"))
        for r in week_rows:
            wd = WEEKDAYS[int(r["day"]) - 1] if r.get("day") else ""
            tnames = "、".join(dict.fromkeys(t.get("teacher_name") for t in (r.get("teacher_info") or []) if t.get("teacher_name")))
            print(f"     {wd} 第{r.get('section')}大节  {r.get('course_name')}  教师:{tnames or '-'}  @{r.get('room_name') or '无需教室'}")
        for e in week_exams:
            wd = WEEKDAYS[int(e["day"]) - 1] if e.get("day") else ""
            print(f"     {wd} 第{e.get('section')}大节  【考试】{e.get('course_name')}  @{e.get('room_name') or '无需教室'}")

    print("=" * 70)
    print("6) 导出文件")
    paths = export_all(args.outdir, term, rows, week_num, week_rows, student, weeks,
                       client.user_info, fetched_at=datetime.now().strftime("%Y-%m-%d %H:%M:%S"),
                       week_exams=week_exams)
    for k, v in paths.items():
        print(f"   {k.upper():<4} {v}  ({os.path.getsize(v)} bytes)")

    print("=" * 70)
    print(f"验证结论：可以获取课表 —— {term.get('term_name')} 共 {len(rows)} 条排课记录、{len(courses)} 门课程。")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except JWError as exc:
        print("调用失败:", exc)
        sys.exit(1)
