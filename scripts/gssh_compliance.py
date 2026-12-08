#!/usr/bin/env python3
"""Validate the GSSH consumer register and detect unregistered Rust consumers.

The register is the evidence base of the GSSH compliance envelope,
GSSH-COMPLIANCE/1 (docs/gssh/GSSH-COMPLIANCE-1.md, decision D22). It is not a
language profile and validating it is not a compliance pass.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGISTER = ROOT / "docs/gssh/consumer-compliance.toml"
PROFILE_CALL = re.compile(
    r"(?:parse_strict_gssh\d|parse_strict\b|admit_v\d|handoff::admit\b"
    r"|select_logic_set|logic_set::select\b|TargetLogic\b)"
)
# GSSH/7 (D21): a consumer that admits scoped logic or selects a logic set.
GSSH7_CALL = re.compile(
    r"(?:parse_strict_gssh7|admit_v7|select_logic_set|logic_set::select\b|TargetLogic\b)"
)
# GSSH/7 "Selecting a logic set": a target verifies a unit before compiling it.
UNIT_VERIFY_CALL = re.compile(r"(?:verify_scoped_unit|logic_set::verify_unit)\b")
LOGIC_SETS = {"provider", "producer", "compile", "dispatch", "pure_only"}
SCAN_ROOTS = (
    (ROOT / "crates", 2),
    (ROOT / "arachnid/crates", 3),
    (ROOT / "integrations/calamares/upstream/goya", 4),
    (ROOT / "tests/maja/differential", 3),
)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--require-complete", action="store_true",
        help="also reject partial or blocked inventory rows; does not verify qualification results",
    )
    args = parser.parse_args(argv)
    try:
        data = tomllib.loads(REGISTER.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as error:
        print(f"GSSH compliance register: {error}", file=sys.stderr)
        return 1

    consumers = data.get("consumer", [])
    errors: list[str] = []
    if not isinstance(consumers, list) or not consumers:
        errors.append("consumer must be a nonempty array of tables")
        consumers = []
    ids: set[str] = set()
    logic_rows: dict[str, dict] = {}
    roots: set[str] = set()
    unavailable_external: list[str] = []
    statuses: Counter[str] = Counter()
    for index, row in enumerate(consumers, start=1):
        if not isinstance(row, dict):
            errors.append(f"consumer row {index}: expected a table")
            continue
        row_errors: list[str] = []
        for field in ("id", "source_root", "profile", "owner", "admitted_subset", "refusal", "status"):
            if not isinstance(row.get(field), str) or not row[field].strip():
                row_errors.append(f"consumer row {index}: {field} must be a nonempty string")
        evidence = row.get("evidence")
        if not isinstance(evidence, list) or not evidence or any(
            not isinstance(path, str) or not path.strip() for path in evidence
        ):
            row_errors.append(f"consumer row {index}: evidence must be a nonempty array of path strings")
        if "external_checkout" in row and not isinstance(row["external_checkout"], bool):
            row_errors.append(f"consumer row {index}: external_checkout must be a boolean")
        desktop_target = row.get("desktop_target", False)
        if not isinstance(desktop_target, bool):
            row_errors.append(f"consumer row {index}: desktop_target must be a boolean")
        window_controls = row.get("window_controls")
        if window_controls is not None and (
            not isinstance(window_controls, str) or not window_controls.strip()
        ):
            row_errors.append(f"consumer row {index}: window_controls must be a nonempty string")
        window_controls_gap = row.get("window_controls_gap")
        if window_controls_gap is not None and (
            not isinstance(window_controls_gap, str) or not window_controls_gap.strip()
        ):
            row_errors.append(f"consumer row {index}: window_controls_gap must be a nonempty string")
        elif window_controls is not None and window_controls_gap is not None:
            row_errors.append(
                f"consumer row {index}: window_controls and window_controls_gap are exclusive"
            )
        elif desktop_target and window_controls is None and window_controls_gap is None:
            # Desktop window-control evidence (GY-GGM/1, GGM-E6005).
            row_errors.append(
                f"consumer row {index}: desktop_target rows must carry window_controls evidence"
                " or name the window_controls_gap"
            )
        elif window_controls_gap is not None and row.get("status") not in {"partial", "blocked"}:
            row_errors.append(
                f"consumer row {index}: a named window_controls_gap keeps the row partial or blocked"
            )
        for field in ("logic_sets", "bridge"):
            if field in row and (not isinstance(row[field], str) or not row[field].strip()):
                row_errors.append(f"consumer row {index}: {field} must be a nonempty string")
        if row_errors:
            errors.extend(row_errors)
            continue
        consumer_id = row.get("id", "")
        source_root = row.get("source_root", "")
        if not consumer_id or consumer_id in ids:
            errors.append(f"missing or duplicate consumer id: {consumer_id!r}")
        ids.add(consumer_id)
        if not source_root:
            errors.append(f"missing source_root for {consumer_id!r}")
        if not row.get("profile"):
            errors.append(f"{consumer_id}: no selected profile or explicit profile range")
        for field in ("owner", "admitted_subset", "refusal"):
            if not row.get(field):
                errors.append(f"{consumer_id}: missing required {field}")
        status = row.get("status")
        if status not in {"implemented", "partial", "pinned", "blocked", "provider"}:
            errors.append(f"{consumer_id}: invalid status {row.get('status')!r}")
        else:
            statuses[status] += 1
        if args.require_complete and status in {"partial", "blocked"}:
            errors.append(f"{consumer_id}: incomplete disposition {status!r}")
        if row.get("external_checkout") and row.get("status") != "blocked":
            errors.append(f"{consumer_id}: unavailable-capable external checkout must stay blocked")
        if not row.get("evidence"):
            errors.append(f"{consumer_id}: no evidence paths")
        evidence_paths = [repo_path(evidence) for evidence in row.get("evidence", [])]
        root_path = repo_path(source_root)
        if root_path is None:
            errors.append(f"{consumer_id}: source root escapes repository: {source_root!r}")
        external_missing = (
            row.get("external_checkout", False)
            and row.get("status") == "blocked"
            and root_path is not None
            and all(path is not None for path in evidence_paths)
            and not any(path.exists() for path in evidence_paths if path is not None)
        )
        if external_missing:
            unavailable_external.append(consumer_id)
            continue
        roots.add(source_root)
        if source_root:
            if root_path is not None and not root_path.is_dir():
                errors.append(f"{consumer_id}: missing source root {source_root!r}")
        for evidence, evidence_path in zip(row.get("evidence", []), evidence_paths):
            if evidence_path is None:
                errors.append(f"{consumer_id}: evidence escapes repository: {evidence!r}")
            elif not evidence_path.exists():
                errors.append(f"{consumer_id}: missing evidence path {evidence!r}")
        logic_rows[consumer_id] = row
        if isinstance(window_controls, str) and window_controls.strip():
            window_controls_path = repo_path(window_controls)
            if window_controls_path is None:
                errors.append(
                    f"{consumer_id}: window_controls escapes repository: {window_controls!r}"
                )
            elif not window_controls_path.exists():
                errors.append(
                    f"{consumer_id}: missing window_controls evidence {window_controls!r}"
                )

    discovered: set[str] = set()
    for scan_root, root_depth in SCAN_ROOTS:
        if not scan_root.is_dir():
            continue
        for source in scan_root.rglob("*.rs"):
            if "/target/" in source.as_posix():
                continue
            if PROFILE_CALL.search(source.read_text(encoding="utf-8", errors="replace")):
                rel = source.relative_to(ROOT)
                discovered.add("/".join(rel.parts[:root_depth]))
    errors.extend(check_logic_sets(logic_rows))
    missing = sorted(discovered - roots)
    if missing:
        errors.append("Rust source uses GSSH admission without a register row: " + ", ".join(missing))

    if errors:
        print("GSSH compliance register failed:", file=sys.stderr)
        for error in errors:
            print(f"- {error}", file=sys.stderr)
        return 1
    print(f"GSSH compliance register: {len(consumers)} consumers/providers registered; {len(discovered)} Rust roots covered")
    print("Status totals: " + ", ".join(f"{status}={statuses[status]}" for status in ("implemented", "pinned", "partial", "blocked", "provider") if statuses[status]))
    if unavailable_external:
        print("External checkouts unavailable and left blocked: " + ", ".join(unavailable_external))
    return 0


def rust_text(root: Path) -> str:
    """All Rust source under a consumer's root, outside build output."""
    if not root.is_dir():
        return ""
    return "\n".join(
        source.read_text(encoding="utf-8", errors="replace")
        for source in sorted(root.rglob("*.rs"))
        if "/target/" not in source.as_posix()
    )


def check_logic_sets(rows: dict[str, dict]) -> list[str]:
    """GSSH/7 logic-set dimension: every consumer that admits scoped logic or
    selects a logic set says what it does with the scoped unit, and the claim
    matches its source."""
    errors: list[str] = []
    for consumer_id, row in rows.items():
        root = repo_path(row["source_root"])
        text = rust_text(root) if root is not None else ""
        uses = bool(GSSH7_CALL.search(text))
        logic = row.get("logic_sets")
        if logic is None:
            if uses:
                errors.append(f"{consumer_id}: uses GSSH/7 admission or selection but declares no logic_sets")
            continue
        if logic not in LOGIC_SETS:
            errors.append(f"{consumer_id}: invalid logic_sets {logic!r}")
            continue
        if "GSSH/7" not in row["profile"]:
            errors.append(f"{consumer_id}: logic_sets needs a profile range that names GSSH/7")
        if not uses:
            errors.append(f"{consumer_id}: logic_sets {logic!r} but no GSSH/7 admission or selection in its source")
        if logic in {"compile", "producer"} and not UNIT_VERIFY_CALL.search(text):
            errors.append(f"{consumer_id}: logic_sets {logic!r} must verify units by sha256 (GY-E1029)")
        bridge = row.get("bridge")
        if logic == "dispatch":
            target = rows.get(bridge) if isinstance(bridge, str) else None
            if target is None or target.get("logic_sets") != "compile":
                errors.append(f"{consumer_id}: dispatch rows name a bridge row whose logic_sets is 'compile'")
        elif bridge is not None:
            errors.append(f"{consumer_id}: only dispatch rows name a bridge")
    return errors


def repo_path(value: str) -> Path | None:
    """Resolve a register path and prevent evidence from escaping the repo."""
    candidate = (ROOT / value).resolve()
    try:
        candidate.relative_to(ROOT.resolve())
    except ValueError:
        return None
    return candidate


if __name__ == "__main__":
    raise SystemExit(main())
