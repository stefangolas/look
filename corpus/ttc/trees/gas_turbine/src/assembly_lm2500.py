"""GE LM2500 marine gas turbine model, full-scale millimetres.

Design reference and dimension provenance: ../LM2500.md.
"""
from cadgen import build123d as bd

from lib.lm2500 import casing, combustor, compressor, drives, frames, turbines
from lib.lm2500.common import group


# Display frame: the engine axis (model Z) maps to +X, so the inlet faces +X;
# model +X maps to +Y and model +Y (up) to +Z. Rows are rotation matrices.
DISPLAY_MATRIX = ((0, 0, 1), (1, 0, 0), (0, 1, 0))


def _display(parts, label):
    frame = bd.Plane(origin=(0, 0, 0), x_dir=(0, 1, 0), z_dir=(1, 0, 0))
    placed = []
    for part in parts:
        moved = part.moved(frame.location)
        moved.label = part.label
        moved.color = part.color
        if hasattr(part, "instance"):
            moved.instance = part.instance
        placed.append(moved)
    model = group(placed, label)
    model.display_matrix = DISPLAY_MATRIX
    return model


def _compressor_parts():
    parts = compressor.compressor_rotor()
    parts += [compressor.blade_row(k)[0] for k in range(1, 17)]
    parts += compressor.stators()
    return parts


def compressor_module():
    return _display(_compressor_parts() + casing.casing(), "LM2500 high-pressure compressor")


def _gas_generator_parts():
    return (frames.inlet() + frames.front_frame() + _compressor_parts() + casing.casing()
            + frames.rear_frame() + combustor.combustor() + turbines.hp_turbine()
            + frames.mid_frame() + drives.transfer_gearbox() + drives.accessories())


def gas_generator_module():
    return _display(_gas_generator_parts(), "LM2500 gas generator")


def power_turbine_module():
    parts = turbines.power_turbine() + frames.turbine_rear_frame() + drives.coupling()
    return _display(parts, "LM2500 power turbine")


def engine_module():
    parts = (_gas_generator_parts() + turbines.power_turbine() + frames.turbine_rear_frame()
             + drives.coupling() + frames.mounts())
    return _display(parts, "LM2500 marine gas turbine")
