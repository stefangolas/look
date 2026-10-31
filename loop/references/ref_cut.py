"""REF-1 probe: the monocoque cut alone (skin - cavity), styled like the row."""
from lib import mono_tub, spec, surfaces


def tub_cut():
    return [surfaces.styled(mono_tub._tub_solid(), "survival_cell", spec.CARBON_GLOSS)]


def skin_only():
    return [surfaces.styled(mono_tub.build_tub_operands()[0], "skin", spec.CARBON_GLOSS)]


def cavity_only():
    return [surfaces.styled(mono_tub.build_tub_operands()[1], "cavity", spec.CARBON_GLOSS)]
