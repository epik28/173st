import unittest

from tools.oracle import placement_variant_corpus


class PlacementVariantCorpusTests(unittest.TestCase):
    def test_native_fixture_covers_preserved_item_variants(self):
        raw = placement_variant_corpus.FIXTURE.read_bytes()
        rows = placement_variant_corpus.parse(raw)
        self.assertEqual(len(rows), 3)
        self.assertEqual(rows[1][0:7],
                         ("log_meta3_south", "17", "3", "3", "true", "1:0", "17:3"))
        self.assertEqual(rows[2][0:7],
                         ("wool_meta14_east", "35", "14", "5", "true", "1:0", "35:14"))

    def test_metadata_mutation_is_rejected(self):
        raw = placement_variant_corpus.FIXTURE.read_bytes()
        mutated = raw.replace(b"17:3", b"17:2", 1)
        with self.assertRaises(ValueError):
            placement_variant_corpus.parse(mutated)


if __name__ == "__main__":
    unittest.main()
