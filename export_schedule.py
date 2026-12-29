# -*- coding: utf-8 -*-
"""把教务系统返回的课表 JSON 导出为 JSON / CSV / Excel（含可视化课表网格）。"""
from __future__ import annotations

import csv
import json
import os
from collections import OrderedDict
from datetime import datetime
from typing import Any, Dict, Iterable, List, Optional

from openpyxl import Workbook
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.utils import get_column_letter

WEEKDAYS = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"]
TEACH_TYPE = {"0": "理论", "1": "实践"}
COURSE_TYPE = {"0": "必修", "1": "选修"}
EXAM_TYPE = {"0": "考试", "1": "考查", "2": "选修"}
MAIN_FLG = {"1": "是", "0": "否"}
SECTION_COUNT = 5  # 页面课表固定 5 大节
SECTION_TIMES = {1: "08:00-09:30", 2: "09:50-11:20", 3: "13:20-14:50", 4: "15:10-16:40", 5: "17:30-19:00"}
SECTION_LABELS = {1: "1-2节", 2: "3-4节", 3: "5-6节", 4: "7-8节", 5: "9-10节"}

# Excel 样式
THIN = Side(style="thin", color="B7C4D6")
BORDER = Border(left=THIN, right=THIN, top=THIN, bottom=THIN)
HEADER_FILL = PatternFill("solid", fgColor="2F5597")
HEADER_FONT = Font(name="微软雅黑", size=11, bold=True, color="FFFFFF")
TITLE_FONT = Font(name="微软雅黑", size=14, bold=True, color="1F3864")
META_FONT = Font(name="微软雅黑", size=10, color="404040")
CELL_FONT = Font(name="微软雅黑", size=10)
COURSE_FONT = Font(name="微软雅黑", size=10, bold=True, color="1F3864")
SECTION_FILL = PatternFill("solid", fgColor="DDEBF7")
CENTER = Alignment(horizontal="center", vertical="center", wrap_text=True)
TOP = Alignment(horizontal="left", vertical="top", wrap_text=True)


def compress_weeks(weeks: Iterable[int]) -> str:
    """[1,2,3,5,7,8] -> '1-3,5,7-8'"""
    ws = sorted(set(int(w) for w in weeks))
    if not ws:
        return ""
    parts, start, prev = [], ws[0], ws[0]
    for w in ws[1:]:
        if w == prev + 1:
            prev = w
            continue
        parts.append(str(start) if start == prev else f"{start}-{prev}")
        start = prev = w
    parts.append(str(start) if start == prev else f"{start}-{prev}")
    return ",".join(parts)


def merge_entries(rows: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    """
    按页面脚本同样的规则合并同一门课的多周记录：
    key = teach_type-day-section-course_name-course_type-exam_type-credit-main_flg-room_name-special_time_start-special_time_end
    """
    merged: "OrderedDict[tuple, Dict[str, Any]]" = OrderedDict()
    for r in rows:
        key = (
            r.get("teach_type"), r.get("day"), r.get("section"), r.get("course_name"),
            r.get("course_type"), r.get("exam_type"), r.get("credit"), r.get("main_flg"),
            r.get("room_name"), r.get("special_time_start"), r.get("special_time_end"),
        )
        if key not in merged:
            item = dict(r)
            item["weeks"] = [r.get("week_num")]
            merged[key] = item
        else:
            if r.get("week_num") not in merged[key]["weeks"]:
                merged[key]["weeks"].append(r.get("week_num"))
    return list(merged.values())


def _teacher_names(row: Dict[str, Any]) -> List[str]:
    names: List[str] = []
    for t in row.get("teacher_info") or []:
        n = t.get("teacher_name")
        if n and n not in names:
            names.append(n)
    if not names and row.get("teacher_name"):
        names.append(row["teacher_name"])
    return names


def term_cell_text(e: Dict[str, Any]) -> str:
    lines = []
    wk = compress_weeks(e["weeks"])
    special = ""
    if e.get("special_time_start"):
        remark = f"({e['special_remark']})" if e.get("special_remark") else ""
        special = f" ({e['special_time_start']}-{e['special_time_end']}){remark}"
    lines.append(f"第{wk}周  {e.get('course_name', '')}{special}")
    room = e.get("room_name") or "无需教室"
    lines.append(f"教室: {room}")
    meta = [f"学分: {e.get('credit')}"]
    for label, mapping in (("课程类型", COURSE_TYPE), ("考核方式", EXAM_TYPE), ("授课类型", TEACH_TYPE)):
        field = {"课程类型": "course_type", "考核方式": "exam_type", "授课类型": "teach_type"}[label]
        meta.append(mapping.get(str(e.get(field)), str(e.get(field))))
    if str(e.get("main_flg")) == "1":
        meta.append("主干课")
    lines.append(" | ".join(meta))
    return "\n".join(lines)


def week_cell_text(e: Dict[str, Any]) -> str:
    lines = [str(e.get("course_name", ""))]
    teachers = _teacher_names(e)
    if teachers:
        lines.append("教师: " + "、".join(teachers))
    lines.append("教室: " + (e.get("room_name") or "无需教室"))
    meta = [f"学分: {e.get('credit')}"]
    meta.append(COURSE_TYPE.get(str(e.get("course_type")), str(e.get("course_type"))))
    meta.append(EXAM_TYPE.get(str(e.get("exam_type")), str(e.get("exam_type"))))
    meta.append(TEACH_TYPE.get(str(e.get("teach_type")), str(e.get("teach_type"))))
    if str(e.get("main_flg")) == "1":
        meta.append("主干课")
    lines.append(" | ".join(meta))
    return "\n".join(lines)


def exam_cell_text(e: Dict[str, Any]) -> str:
    sec = int(e.get("section") or 0)
    lines = [f"【考试】{e.get('course_name', '')}"]
    lines.append(f"时间: {SECTION_TIMES.get(sec, '')}({SECTION_LABELS.get(sec, '')})")
    lines.append("教室: " + (e.get("room_name") or "无需教室"))
    lines.append(f"考核方式: {e.get('exam_type') or '考试'}")
    return "\n".join(lines)


def build_grid(entries: List[Dict[str, Any]], text_fn, section_count: int = SECTION_COUNT):
    """返回 (grid, used_sections, used_days)。grid[section-1][day-1] = 文本"""
    max_section = max([section_count] + [int(e["section"]) for e in entries if e.get("section")])
    grid = [["" for _ in range(7)] for _ in range(max_section)]
    order = sorted(entries, key=lambda e: (int(e.get("week_num") or e["weeks"][0] or 0),
                                           int(e["day"]), int(e["section"])))
    for e in order:
        d, s = int(e["day"]) - 1, int(e["section"]) - 1
        if 0 <= d < 7 and 0 <= s < max_section:
            txt = text_fn(e)
            grid[s][d] = (grid[s][d] + "\n" + "-" * 18 + "\n" + txt) if grid[s][d] else txt
    return grid, max_section


def _style_header(ws, row: int, ncols: int):
    for c in range(1, ncols + 1):
        cell = ws.cell(row=row, column=c)
        cell.fill = HEADER_FILL
        cell.font = HEADER_FONT
        cell.alignment = CENTER
        cell.border = BORDER
    ws.row_dimensions[row].height = 26


def _write_grid_sheet(ws, title: str, subtitle: str, entries: List[Dict[str, Any]],
                      text_fn, section_labels: Optional[List[str]] = None,
                      extra_rows: Optional[List[Dict[str, Any]]] = None,
                      extra_text_fn=None):
    grid, nsec = build_grid(entries, text_fn)
    if extra_rows and extra_text_fn:
        egrid, esec = build_grid(extra_rows, extra_text_fn)
        nsec = max(nsec, esec)
        grid += [["" for _ in range(7)] for _ in range(nsec - len(grid))]
        for s in range(len(egrid)):
            for d in range(7):
                if egrid[s][d]:
                    sep = "\n" + "-" * 18 + "\n"
                    grid[s][d] = (grid[s][d] + sep + egrid[s][d]) if grid[s][d] else egrid[s][d]
    ncols = 1 + 7
    ws.merge_cells(start_row=1, start_column=1, end_row=1, end_column=ncols)
    ws.cell(row=1, column=1, value=title).font = TITLE_FONT
    ws.cell(row=1, column=1).alignment = Alignment(horizontal="center", vertical="center")
    ws.row_dimensions[1].height = 30

    ws.merge_cells(start_row=2, start_column=1, end_row=2, end_column=ncols)
    ws.cell(row=2, column=1, value=subtitle).font = META_FONT
    ws.cell(row=2, column=1).alignment = Alignment(horizontal="center", vertical="center")
    ws.row_dimensions[2].height = 20

    header_row = 4
    ws.cell(row=header_row, column=1, value="节次")
    for i, wd in enumerate(WEEKDAYS):
        ws.cell(row=header_row, column=2 + i, value=wd)
    _style_header(ws, header_row, ncols)

    if section_labels is None:
        section_labels = [f"第{i + 1}大节\n{SECTION_TIMES.get(i + 1, '')}" for i in range(nsec)]
    for s in range(nsec):
        r = header_row + 1 + s
        c = ws.cell(row=r, column=1, value=section_labels[s] if s < len(section_labels) else f"第{s + 1}大节")
        c.fill = SECTION_FILL
        c.font = Font(name="微软雅黑", size=10, bold=True, color="1F3864")
        c.alignment = CENTER
        c.border = BORDER
        max_lines = 2
        for d in range(7):
            cell = ws.cell(row=r, column=2 + d, value=grid[s][d] or None)
            cell.alignment = TOP
            cell.border = BORDER
            if grid[s][d]:
                cell.font = CELL_FONT
                # 每个格子内第一行（课程名）加粗不方便单独设置，这里统一字体，靠换行区分
                max_lines = max(max_lines, grid[s][d].count("\n") + 1)
            else:
                cell.fill = PatternFill("solid", fgColor="F7F9FC")
        ws.row_dimensions[r].height = max(64, max_lines * 15.5 + 10)

    ws.column_dimensions["A"].width = 12
    for i in range(7):
        ws.column_dimensions[get_column_letter(2 + i)].width = 30
    ws.freeze_panes = ws.cell(row=header_row + 1, column=2)
    ws.sheet_view.showGridLines = False
    ws.page_setup.orientation = "landscape"
    ws.page_setup.fitToWidth = 1
    ws.sheet_properties.pageSetUpPr.fitToPage = True


def _write_detail_sheet(ws, rows: List[Dict[str, Any]], week_mode: bool = False):
    headers = ["序号", "学期", "课程名称", "星期", "节次", "周次", "教室", "学分",
               "授课类型", "课程类型", "考核方式", "是否主干", "教师", "教学计划ID", "任务ID"]
    ws.append(headers)
    _style_header(ws, 1, len(headers))
    for i, r in enumerate(sorted(rows, key=lambda x: (int(x.get("week_num") or 0), int(x.get("day") or 0),
                                                      int(x.get("section") or 0), str(x.get("course_name"))) ), 1):
        ws.append([
            i, r.get("term_id"), r.get("course_name"),
            f"{WEEKDAYS[int(r['day']) - 1]}({r['day']})" if r.get("day") else "",
            r.get("section"), r.get("week_num"), r.get("room_name") or "", r.get("credit"),
            TEACH_TYPE.get(str(r.get("teach_type")), r.get("teach_type")),
            COURSE_TYPE.get(str(r.get("course_type")), r.get("course_type")),
            EXAM_TYPE.get(str(r.get("exam_type")), r.get("exam_type")),
            MAIN_FLG.get(str(r.get("main_flg")), r.get("main_flg")),
            "、".join(_teacher_names(r)) if week_mode else (r.get("teacher_name") or ""),
            r.get("plan_id"), r.get("task_id"),
        ])
    widths = [6, 9, 34, 11, 6, 6, 30, 7, 9, 9, 9, 9, 18, 18, 20]
    for i, w in enumerate(widths, 1):
        ws.column_dimensions[get_column_letter(i)].width = w
    for row in ws.iter_rows(min_row=2, max_row=ws.max_row, max_col=len(headers)):
        for cell in row:
            cell.font = CELL_FONT
            cell.border = BORDER
            cell.alignment = Alignment(vertical="center", wrap_text=True,
                                       horizontal="center" if cell.column in (1, 2, 4, 5, 6, 8, 9, 10, 11, 12) else "left")
    ws.freeze_panes = "A2"
    ws.auto_filter.ref = f"A1:{get_column_letter(len(headers))}{ws.max_row}"


def _write_summary_sheet(ws, meta: Dict[str, Any]):
    ws.column_dimensions["A"].width = 22
    ws.column_dimensions["B"].width = 88
    ws.cell(row=1, column=1, value="课表获取结果汇总").font = TITLE_FONT
    ws.merge_cells("A1:B1")
    r = 3
    for k, v in meta.items():
        a = ws.cell(row=r, column=1, value=k)
        b = ws.cell(row=r, column=2, value=v if not isinstance(v, (list, tuple)) else "、".join(map(str, v)))
        a.font = Font(name="微软雅黑", size=10, bold=True, color="1F3864")
        a.fill = SECTION_FILL
        a.alignment = Alignment(vertical="center", wrap_text=True)
        a.border = BORDER
        b.font = CELL_FONT
        b.alignment = Alignment(vertical="center", wrap_text=True)
        b.border = BORDER
        ws.row_dimensions[r].height = 22
        r += 1
    ws.sheet_view.showGridLines = False


def detail_to_csv(rows: List[Dict[str, Any]], path: str):
    headers = ["序号", "学期", "课程名称", "星期", "节次", "周次", "教室", "学分",
               "授课类型", "课程类型", "考核方式", "是否主干", "教学计划ID"]
    with open(path, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(headers)
        for i, r in enumerate(sorted(rows, key=lambda x: (int(x.get("week_num") or 0), int(x.get("day") or 0),
                                                          int(x.get("section") or 0), str(x.get("course_name"))) ), 1):
            w.writerow([
                i, r.get("term_id"), r.get("course_name"),
                WEEKDAYS[int(r["day"]) - 1] if r.get("day") else "",
                r.get("section"), r.get("week_num"), r.get("room_name") or "", r.get("credit"),
                TEACH_TYPE.get(str(r.get("teach_type")), r.get("teach_type")),
                COURSE_TYPE.get(str(r.get("course_type")), r.get("course_type")),
                EXAM_TYPE.get(str(r.get("exam_type")), r.get("exam_type")),
                MAIN_FLG.get(str(r.get("main_flg")), r.get("main_flg")),
                r.get("plan_id"),
            ])


def _write_exam_sheet(ws, exams: List[Dict[str, Any]]):
    """当周考试安排明细。"""
    headers = ["序号", "学期", "课程名称", "星期", "节次", "时间", "考试类型", "教室", "学分"]
    ws.append(headers)
    _style_header(ws, 1, len(headers))
    for i, e in enumerate(sorted(exams, key=lambda x: (int(x.get("day") or 0), int(x.get("section") or 0))), 1):
        sec = int(e.get("section") or 0)
        ws.append([
            i, e.get("term_id"), e.get("course_name"),
            f"{WEEKDAYS[int(e['day']) - 1]}({e['day']})" if e.get("day") else "",
            f"{SECTION_LABELS.get(sec, sec)}(第{sec}大节)" if sec else "",
            SECTION_TIMES.get(sec, ""), e.get("exam_type") or "考试",
            e.get("room_name") or "", e.get("credit"),
        ])
    for i, w in enumerate([6, 9, 36, 11, 13, 14, 10, 28, 7], 1):
        ws.column_dimensions[get_column_letter(i)].width = w
    for row in ws.iter_rows(min_row=2, max_row=ws.max_row, max_col=len(headers)):
        for cell in row:
            cell.font = CELL_FONT
            cell.border = BORDER
            cell.alignment = Alignment(vertical="center", wrap_text=True,
                                       horizontal="center" if cell.column in (1, 2, 4, 5, 6, 7, 9) else "left")
    ws.freeze_panes = "A2"


def export_all(outdir: str, term: Dict[str, Any], rows: List[Dict[str, Any]],
               week_num: Optional[int], week_rows: List[Dict[str, Any]],
               student: Optional[Dict[str, Any]], weeks: Optional[List[Dict[str, Any]]],
               user_info: Dict[str, Any], fetched_at: Optional[str] = None,
               week_exams: Optional[List[Dict[str, Any]]] = None) -> Dict[str, str]:
    """写出 JSON / CSV / XLSX，返回各文件路径。"""
    os.makedirs(outdir, exist_ok=True)
    week_exams = week_exams or []
    fetched_at = fetched_at or datetime.now().strftime("%Y-%m-%d %H:%M:%S")
    term_id = term.get("term_id", "")
    student_name = (student or {}).get("student_name") or user_info.get("userName", "")
    student_no = (student or {}).get("student_number") or ""
    class_name = ((student or {}).get("class_info") or {}).get("class_name", "")
    dept_name = (((student or {}).get("class_info") or {}).get("department_info") or {}).get("department_name", "")

    entries = merge_entries(rows)
    courses = sorted({r.get("course_name") for r in rows if r.get("course_name")})

    meta = OrderedDict()
    meta["学生姓名"] = student_name
    meta["学号"] = student_no
    meta["专业/班级"] = f"{dept_name} {class_name}".strip()
    meta["学年学期"] = f"{term.get('term_name', '')}（term_id={term_id}）"
    meta["学期起止"] = f"{(term.get('start_date') or '')[:10]} ~ {(term.get('end_date') or '')[:10]}"
    meta["当前教学周"] = f"第{week_num}周" if week_num else "未知"
    meta["学期课表原始记录数"] = len(rows)
    meta["合并同课程多周后条目数"] = len(entries)
    meta["课程门数"] = len(courses)
    meta["课程列表"] = courses
    meta["周次范围"] = compress_weeks([r.get("week_num") for r in rows if r.get("week_num")])
    if week_num is not None:
        meta["本周课程记录数"] = len(week_rows)
        meta["本周考试记录数"] = len(week_exams)
    meta["数据获取时间"] = fetched_at
    meta["数据来源接口"] = "POST /api/process/execute（type=P00，页面数据源 studentTermCourseTable / studentDayCourseTable）"

    # ---- JSON
    json_path = os.path.join(outdir, "课表_学期.json")
    payload = {
        "meta": {
            "student": {"name": student_name, "student_number": student_no,
                        "department": dept_name, "class_name": class_name},
            "user_info": user_info, "fetched_at": fetched_at,
            "term": term, "week_num": week_num,
        },
        "rows": rows,
        "week_rows": week_rows,
        "week_exams": week_exams,
    }
    with open(json_path, "w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=1)

    # ---- CSV
    csv_path = os.path.join(outdir, "课表_学期.csv")
    detail_to_csv(rows, csv_path)

    # ---- XLSX
    xlsx_path = os.path.join(outdir, "课表_学期.xlsx")
    wb = Workbook()
    ws = wb.active
    ws.title = "学期课表"
    title = f"{term.get('term_name', '')} 学期课表 — {student_name}（{student_no}）"
    _write_grid_sheet(
        ws, title,
        f"专业/班级: {dept_name} {class_name}    学期: {term_id}    数据获取: {fetched_at}    共 {len(courses)} 门课程 / {len(rows)} 条记录",
        entries, term_cell_text,
    )

    ws2 = wb.create_sheet("课程明细")
    _write_detail_sheet(ws2, rows, week_mode=False)

    if week_num is not None:
        ws3 = wb.create_sheet(f"周课表(第{week_num}周)")
        wk_entries = merge_entries(week_rows)
        _write_grid_sheet(
            ws3, f"第{week_num}周 周课表 — {student_name}（{student_no}）",
            f"{term.get('term_name', '')}    本周 {len(week_rows)} 条课程记录 / {len(wk_entries)} 个上课时段 / {len(week_exams)} 场考试    数据获取: {fetched_at}",
            wk_entries, week_cell_text,
            extra_rows=week_exams, extra_text_fn=exam_cell_text,
        )
        ws3b = wb.create_sheet("周课表明细")
        _write_detail_sheet(ws3b, week_rows, week_mode=True)
        if week_exams:
            ws3c = wb.create_sheet(f"第{week_num}周考试")
            _write_exam_sheet(ws3c, week_exams)

    ws4 = wb.create_sheet("汇总")
    _write_summary_sheet(ws4, meta)
    wb.save(xlsx_path)

    return {"json": json_path, "csv": csv_path, "xlsx": xlsx_path}
