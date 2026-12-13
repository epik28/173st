"""Review retained POPULATE-001 evidence before optional protocol executions."""

import json
from pathlib import Path
import subprocess

from populate_run import (ROOT, FIXTURES, EXAMPLE, REQUIRED, PopulateError,
                          compare, expected_commands, jar_path, parse_audit,
                          parse_input, parse_output, source_snapshot, validate_audit)
from run import sha256
import populate_corpus as pc


def require(value, message):
    if not value:
        raise PopulateError(message)


def retained(path, directory):
    path = Path(path)
    require(not path.is_symlink() and path.is_file(), "missing/symlinked retained file: " + str(path))
    require(path.resolve().is_relative_to(directory), "retained file escapes report directory")
    return path.read_bytes()


def verify_populate(report_path, report, protocol=False):
    try:
        return _verify_populate(Path(report_path), report, protocol)
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise SystemExit("invalid populate evidence: " + str(error)) from error


def _verify_populate(report_path, report, protocol):
    directory = report_path.resolve().parent
    require(report.get("suite") == "populate" and report.get("status") == "pass",
            "successful populate report required")
    require(report.get("rust_dirty") is False, "clean Rust snapshot required")
    jar = jar_path(ROOT)
    commands = expected_commands(ROOT, directory, jar)
    processes = report["processes"]
    for label in REQUIRED:
        process = processes[label]
        require(type(process.get("returncode")) is int and process["returncode"] == 0
                and process.get("timeout") is False and process.get("error") is None,
                "failed process: " + label)
        require(process.get("command") == commands[label] and process.get("cwd") == str(ROOT),
                "command/cwd differs: " + label)
        for stream in ("stdout", "stderr"):
            expected = directory / (label + "." + stream)
            require(process.get(stream) == str(expected), "process artifact path differs: " + label)
            require(report["log_paths"][label][stream] == str(expected), "log path differs: " + label)
            require(sha256(retained(expected, directory)) == process[stream + "_sha256"],
                    "process log hash differs: " + label)
    revision = retained(directory / "git-revision.stdout", directory).decode().strip()
    require(revision == report["rust_revision"] and len(revision) == 40, "revision metadata differs")
    require(not retained(directory / "git-dirty.stdout", directory), "recorded working tree was dirty")
    snapshot = report["source_hashes"]
    require(snapshot == report["source_hashes_after"] == source_snapshot(ROOT), "source snapshot differs")
    for name, digest in snapshot.items():
        if digest is not None:
            require(sha256(retained(directory / "sources" / name, directory)) == digest,
                    "retained source differs: " + name)
    for tool in ("java", "javac", "rustc", "cargo"):
        actual = (retained(directory / ("version-" + tool + ".stdout"), directory)
                  + retained(directory / ("version-" + tool + ".stderr"), directory)).decode().strip()
        require(actual == report["runtime_versions"][tool], "runtime version metadata differs")
    require(report.get("jar_path") == str(jar)
            and report["reference_jar_sha256"] == sha256(jar.read_bytes()), "original JAR differs")
    pinned = json.loads((ROOT / FIXTURES / "summary.json").read_text())
    require(pinned["class_sha256"] == pc.native_hashes(jar), "pinned native class hashes differ")
    classes = directory / "classes"
    require(not classes.is_symlink() and classes.is_dir(), "compiled adapter directory invalid")
    class_hashes = {str(p.relative_to(classes)): sha256(retained(p, directory))
                    for p in classes.rglob("*.class")}
    require(class_hashes and class_hashes == report["adapter_class_hashes"], "compiled adapter differs")
    require(sha256(retained(directory / EXAMPLE, directory)) == report["rust_binary_sha256"],
            "retained executable differs")
    raw = retained(directory / "input.tsv", directory)
    require(sha256(raw) == report["input_sha256"], "retained input differs")
    cases = parse_input(raw)
    require(len(cases) == report["case_count"] and report["scenario"] in ("pinned", "custom"),
            "case count or scenario origin differs")
    if report["scenario"] == "pinned":
        require(raw == (ROOT / FIXTURES / "input.tsv").read_bytes(), "pinned input differs")
    outputs, audits = [], []
    for label in ("java-run", "java-repeat", "rust-run"):
        output = retained(directory / (label + ".stdout"), directory)
        parse_output(output, cases)
        outputs.append(output)
        if label != "rust-run":
            audits.append(parse_audit(retained(directory / (label + ".stderr"), directory)))
    for audit in audits:
        validate_audit(audit, cases, outputs[0], jar, pinned)
    require(outputs[0] == outputs[1] and audits[0] == audits[1], "native results not repeatable")
    require(sha256(outputs[0]) == report["reference_output_sha256"]
            and sha256(outputs[2]) == report["rust_output_sha256"], "output hash metadata differs")
    if report["scenario"] == "pinned":
        require(outputs[0] == (ROOT / FIXTURES / "native.tsv").read_bytes(), "native fixture differs")
    comparison = compare(outputs[0], outputs[2], cases)
    require(comparison["mismatch_count"] == 0 and all(report[key] == value
                                                      for key, value in comparison.items()),
            "comparison summary differs")
    mutations = mutation_checks(outputs[0], cases)
    checks = 0
    if protocol:
        for bad in malformed_inputs(raw):
            for label in ("java-run", "rust-run"):
                result = subprocess.run(commands[label], cwd=ROOT, input=bad,
                                        capture_output=True, timeout=240, check=False)
                require(result.returncode != 0 and not result.stdout and bool(result.stderr),
                        "malformed input not atomically rejected: " + label)
                checks += 1
    print(f"PASS: saved populate evidence; output mutations={mutations}; malformed executions={checks}")
    return 0


def mutation_checks(output, cases):
    changed_inputs = pc.mutations(output, cases)
    pinned = json.loads((ROOT / FIXTURES / "summary.json").read_text())["native_sha256"]
    for label, changed in changed_inputs.items():
        try:
            parse_output(changed, cases)
        except PopulateError:
            continue
        if sha256(changed) != pinned:
            continue
        raise PopulateError("output mutation not rejected: " + label)
    return len(changed_inputs)


def malformed_inputs(raw):
    first = raw.splitlines(keepends=True)[0]
    parts = first.decode("ascii").rstrip("\n").split("\t")
    short = "\t".join(parts[:6]) + "\n"
    bad_hex = list(parts)
    bad_hex[5] = "zz"
    bad_kind = list(parts)
    bad_kind[4] = "flat"
    extra = first.rstrip(b"\n") + b"\textra\n"
    return [b"", raw.rstrip(b"\n"), first + first, first + short.encode(),
            ("\t".join(bad_hex) + "\n").encode(), ("\t".join(bad_kind) + "\n").encode(),
            extra, b"\xff\t0\t0\t0\n"]
