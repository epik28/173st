"""Native BLOCK-ORIENT-003 special-block placement metadata corpus checks."""
import json
import unittest

from tools.oracle import block_orient_corpus as corpus


class BlockOrientCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw = corpus.OUTPUT.read_bytes()
        cls.rows = corpus.parse(cls.raw)
        cls.by_id = {row["id"]: row for row in cls.rows}

    def test_retained_fixture_matches_repeated_pinned_native_capture(self):
        report = corpus.verify()
        self.assertEqual(report["cases"], len(corpus.expected_case_ids()))
        self.assertTrue(report["repeat_identical"])
        self.assertEqual(report["jar_sha256"], corpus.JAR_SHA)

    def test_every_special_registry_id_is_covered_with_all_axes(self):
        items = {int(row["item"]) for row in self.rows}
        self.assertEqual(items, set(corpus.IDS))
        for item in corpus.IDS:
            rows = [row for row in self.rows if int(row["item"]) == item]
            self.assertEqual({int(row["side"]) for row in rows}, set(corpus.SIDES))
            self.assertEqual({int(row["yaw"]) for row in rows}, set(corpus.YAWS))
            self.assertEqual({int(row["pitch"]) for row in rows}, set(corpus.PITCHES))
            self.assertEqual(
                {row["neighbor"] for row in rows}, set(corpus.NEIGHBORS)
            )

    def test_pitch_never_changes_a_captured_placement(self):
        for row in self.rows:
            if row["pitch"] == "0":
                continue
            base = self.by_id[row["id"].replace(f"_p{row['pitch']}_", "_p0_")]
            for key in corpus.FIELDS:
                if key not in {"id", "pitch"}:
                    self.assertEqual(row[key], base[key], f"{row['id']} {key}")

    def test_native_orientation_rules(self):
        # Torch/redstone-torch metadata points away from the clicked face.
        for side, meta in {1: 5, 2: 4, 3: 3, 4: 2, 5: 1}.items():
            row = self.by_id[f"b50_d0_s{side}_y0_p0_nair"]
            self.assertEqual(row["accepted"], "true")
            self.assertEqual(row["target_after"], f"50:{meta}")
        # A bottom-face click has no ceiling torch: it needs floor support.
        self.assertEqual(self.by_id["b50_d0_s0_y0_p0_nair"]["accepted"], "false")
        self.assertEqual(
            self.by_id["b50_d0_s0_y0_p0_nsolid_below"]["target_after"], "50:5"
        )
        # Stairs rotate with the player yaw: 0->2, 90->1, 180->3, 270->0.
        for yaw, meta in {0: 2, 90: 1, 180: 3, 270: 0}.items():
            row = self.by_id[f"b53_d0_s1_y{yaw}_p0_nair"]
            self.assertEqual(row["target_after"], f"53:{meta}")
            self.assertEqual(self.by_id[f"b67_d0_s1_y{yaw}_p0_nair"]["target_after"],
                             f"67:{meta}")
        # Slabs keep the item variant and ignore the clicked face.
        for damage in (0, 1, 2):
            for side in corpus.SIDES:
                row = self.by_id[f"b44_d{damage}_s{side}_y0_p0_nair"]
                self.assertEqual(row["accepted"], "true")
                self.assertEqual(row["target_after"], f"44:{damage}")
        # Ladders use the clicked wall face 2..5 and reject top/bottom.
        for side, meta in {2: 2, 3: 3, 4: 4, 5: 5}.items():
            self.assertEqual(self.by_id[f"b65_d0_s{side}_y0_p0_nair"]["target_after"],
                             f"65:{meta}")
        for side in (0, 1):
            self.assertEqual(self.by_id[f"b65_d0_s{side}_y0_p0_nair"]["accepted"], "false")

    def test_support_rules_need_a_loaded_support_cell(self):
        # Rails/plates/fence/snow accept the top face (clicked stone below) and
        # reject a side face with no support below, then accept it with one.
        for item in (27, 28, 66, 70, 72, 78, 85):
            self.assertEqual(self.by_id[f"b{item}_d0_s1_y0_p0_nair"]["accepted"], "true")
            self.assertEqual(self.by_id[f"b{item}_d0_s2_y0_p0_nair"]["accepted"], "false")
            self.assertEqual(
                self.by_id[f"b{item}_d0_s2_y0_p0_nsolid_below"]["accepted"], "true"
            )
        # Cactus needs sand below and no solid horizontal neighbour.
        self.assertEqual(self.by_id["b81_d0_s0_y0_p0_nsand_below"]["accepted"], "true")
        self.assertEqual(self.by_id["b81_d0_s0_y0_p0_nsolid_below"]["accepted"], "false")
        # Wheat block item is rejected everywhere in the captured contexts.
        for row in self.rows:
            if row["item"] == "59":
                self.assertEqual(row["accepted"], "false")

    def test_occupied_target_is_rejected_except_snow_stacking(self):
        for row in self.rows:
            if row["neighbor"] != "same_target":
                continue
            if row["item"] == "78" and row["side"] == "1":
                self.assertEqual(row["accepted"], "true")
                self.assertEqual(row["stack_after"], row["stack_before"])
            else:
                self.assertEqual(row["accepted"], "false", row["id"])

    def test_audit_pins_jar_classes_and_untouched_accepted_fixtures(self):
        audit = json.loads(corpus.AUDIT.read_text())
        self.assertEqual(audit["jar_sha256"], corpus.JAR_SHA)
        self.assertEqual(audit["captures"], 2)
        self.assertTrue(audit["repeat_identical"])
        self.assertTrue(audit["independent_repeat_identical"])
        self.assertEqual(audit["world_constructors"], 0)
        self.assertFalse(audit["save_access"])
        self.assertEqual(audit["rotation_fields"], {"yaw": "sn.aS", "pitch": "sn.aT"})
        self.assertEqual(audit["output_sha256"], corpus.sha(self.raw))
        for name, pinned in audit["accepted_fixtures"].items():
            self.assertEqual(corpus.sha((corpus.ROOT / name).read_bytes()), pinned, name)

    def test_deliberate_mutations_are_rejected(self):
        header = self.raw.split(b"\n", 1)[0]
        line = next(
            line for line in self.raw.splitlines()
            if line.startswith(b"b27_d0_s0_y0_p0_nair\t")
        )
        accepted_line = next(
            line
            for line in self.raw.splitlines()
            if line.startswith(b"b53_d0_s1_y0_p0_nair\t")
        )
        mutations = [
            self.raw.replace(header, header + b"x", 1),
            self.raw.replace(b"\t1\t" + corpus.JAR_SHA.encode(), b"\t1\t" + b"0" * 64, 1),
            self.raw.replace(line, line.replace(b"\t0\t0\t0\tair\t", b"\t0\t90\t0\tair\t", 1), 1),
            self.raw.replace(accepted_line, accepted_line.replace(b"\ttrue\t", b"\tfalse\t", 1), 1),
            self.raw.replace(accepted_line, accepted_line.replace(b"\t53:2\t", b"\t53:9\t", 1), 1),
            self.raw.replace(line + b"\n", b"", 1),
            self.raw.replace(line + b"\n", line + b"\n" + line + b"\n", 1),
            self.raw.replace(b"=1:0,0:-1:0", b"=1:1,0:-1:0", 1),
        ]
        for index, mutated in enumerate(mutations):
            self.assertTrue(mutated != self.raw, f"mutation {index} did not change bytes")
            with self.assertRaises(ValueError, msg=f"mutation {index} was accepted"):
                corpus.parse(mutated)


if __name__ == "__main__":
    unittest.main()
