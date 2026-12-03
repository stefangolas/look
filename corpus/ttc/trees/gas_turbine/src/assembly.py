"""Dual-engine corpus entry points for the longitudinal turbine cutaway.

The compressor follows the axial-to-radial flow arrangement described by GE.
The three-stage station table and dimensions belong to this concept model.
https://www.geaerospace.com/news/articles/product-technology/workhorse-t700-continues-deliver
"""
from lib.params import group
from lib.intake import intake
from lib.compressor import compressor


def compressor_module():
    return group([*intake(), *compressor()], "Axi-centrifugal compressor")
