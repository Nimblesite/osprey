"""The chance of every result of an OpenQASM 2 file, from Qiskit's own reader and its state vectors, in the words of the Osprey program.
Usage: python3 oracle.py PROGRAM (needs `pip install qiskit`)."""
import os, re, sys

import numpy
import qiskit
from qiskit import QiskitError, qasm2
from qiskit.quantum_info import Operator, Statevector

LIBRARY = open(os.path.join(os.path.dirname(qiskit.__file__), "qasm/libs/qelib1.inc"), encoding="utf-8").read()
TINY = 1e-13
SEEN = [Operator(numpy.diag([1, 0])), Operator(numpy.diag([0, 1]))]
BACK = [SEEN[0], Operator([[0, 1], [0, 0]])]
# Qiskit reads `include "qelib1.inc"` as the shorter list of gates in the paper, so its longer file goes in as text


def last_looks(circuit):
    """The numbers of the measurements at the end: nothing after them touches their qubit or their bit."""
    touched, last = set(), set()
    for number, step in reversed(list(enumerate(circuit.data))):
        used = {*step.qubits, *step.clbits}
        if step.operation.name == "measure" and not used & touched:
            last.add(number)
        if step.operation.name != "barrier":
            touched |= used | ({*step.operation.condition[0]} if step.operation.name == "if_else" else set())
    return last


def after(worlds, step, circuit):
    """Every world, given as (bits, state), after one step."""
    operation, qubits = step.operation, [circuit.find_bit(q).index for q in step.qubits]
    for bits, state in worlds:
        if operation.name == "barrier":
            yield bits, state
        elif operation.name in ("measure", "reset"):
            for value, part in enumerate(SEEN if operation.name == "measure" else BACK):
                left = state.evolve(part, qubits)
                if numpy.vdot(left.data, left.data).real > TINY:
                    place = [circuit.find_bit(c).index for c in step.clbits]
                    yield {**bits, **{i: value for i in place}}, left
        elif operation.name == "if_else":
            register, value = operation.condition
            if sum(bits.get(circuit.find_bit(c).index, 0) << i for i, c in enumerate(register)) == value:
                inner = operation.blocks[0]
                outer = {q: step.qubits[i] for i, q in enumerate(inner.qubits)} | {c: step.clbits[i] for i, c in enumerate(inner.clbits)}
                here = [(bits, state)]
                for one in inner.data:
                    here = list(after(here, one.replace(qubits=[outer[q] for q in one.qubits], clbits=[outer[c] for c in one.clbits]), circuit))
                yield from here
            else:
                yield bits, state
        else:
            yield bits, state.evolve(Operator(operation), qubits)


def chances(circuit):
    worlds, last, late = [({}, Statevector.from_int(0, 2**circuit.num_qubits))], last_looks(circuit), {}
    for number, step in enumerate(circuit.data):
        if number in last:
            late[circuit.find_bit(step.clbits[0]).index] = circuit.find_bit(step.qubits[0]).index
        else:
            worlds = list(after(worlds, step, circuit))
    found = {}
    for bits, state in worlds:
        for i in numpy.flatnonzero(numpy.abs(state.data) ** 2 > TINY):
            every = {**bits, **{bit: int(i) >> qubit & 1 for bit, qubit in late.items()}} if circuit.num_clbits else dict(enumerate(int(i) >> q & 1 for q in range(circuit.num_qubits)))
            registers, find = (circuit.cregs, lambda b: every.get(circuit.find_bit(b).index, 0)) if circuit.num_clbits else (circuit.qregs, lambda b: every[circuit.find_bit(b).index])
            key = " ".join("".join(str(find(b)) for b in reversed(register)) for register in reversed(registers))
            found[key] = found.get(key, 0.0) + abs(state.data[i]) ** 2
    return found


def answer(text):
    try:
        circuit = qasm2.loads(re.sub(r'include\s*"qelib1.inc"\s*;', lambda _: LIBRARY, text, count=1))
        if circuit.num_qubits > 20 or circuit.num_clbits > 62:  # as far as the Osprey program goes
            return "no such circuit"
        found = chances(circuit)
    except QiskitError:  # refused as a text, or a gate in it has no matrix: an angle without a value, an opaque gate
        return "no such circuit"
    return "\n".join(f"{key} {value:.6f}" for key, value in sorted(found.items()) if value >= 5e-7)


if __name__ == "__main__":
    print(answer(open(sys.argv[1], encoding="utf-8").read()))
