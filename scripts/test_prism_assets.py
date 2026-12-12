import hashlib
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from prepare_prism_android import download, encoder_classes


class PrismAssetsTest(unittest.TestCase):
    def test_dependency_cycle_and_shared_leaf(self):
        graph = {"com.epsilon.A": {"com.epsilon.B", "com.google.gson.C"},
                 "com.epsilon.B": {"com.epsilon.A", "com.google.gson.C"}}
        self.assertEqual(encoder_classes(graph, ["com.epsilon.A"]),
                         {"com.epsilon.A", "com.epsilon.B", "com.google.gson.C"})

    def test_unexpected_transitive_dependency_is_rejected(self):
        with self.assertRaises(ValueError):
            encoder_classes({"com.epsilon.A": ["external.Unknown"]}, ["com.epsilon.A"])

    def test_cache_is_verified_before_replacement(self):
        with TemporaryDirectory() as directory, patch.dict(os.environ, {"PRISM_ASSET_DIR": directory}):
            source = Path(directory) / "model.zip"
            target = Path(directory) / "out" / source.name
            target.parent.mkdir()
            source.write_bytes(b"original")
            expected = hashlib.sha256(source.read_bytes()).hexdigest()
            download(target, expected, "unused")
            source.write_bytes(b"corrupt")
            with self.assertRaises(ValueError):
                download(target, expected, "unused")
            self.assertEqual(target.read_bytes(), b"original")
