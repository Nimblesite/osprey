# osprey: flavor=python
"""Adds two tensors on host lists, then on GPU buffers, and reads each sum back."""
from tensors import Cpu, Gpu, Model


def shown(label, total):
    match total:
        case Success(value=value):
            return print(f"{label} {Model.at(value, 0)} {Model.at(value, 1)}")
        case Error(message=message):
            return print(message)


def on_lists():
    return shown("lists", Model.plus([toFloat32(1.0), toFloat32(2.0)], [toFloat32(10.0), toFloat32(20.0)]))


def on_device():
    match toGpu([toFloat32(1.0), toFloat32(2.0)]):
        case Success(value=value):
            return shown("device", Model.plus(value, value))
        case Error(message=message):
            return print(toString(message))


def main():
    Cpu.on_lists(on_lists)
    Gpu.on_gpu(on_device)
