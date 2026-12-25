import unittest
from total import total


class Total(unittest.TestCase):
    def test_aplica_el_iva(self):
        self.assertAlmostEqual(total([100]), 121)
