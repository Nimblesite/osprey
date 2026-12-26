"""What RDKit makes of every molecule in a SMILES file, in the words of the Osprey program. Usage: python3 oracle.py PROGRAM
(needs `pip install rdkit`)."""
import re, sys

from rdkit import Chem, RDLogger
from rdkit.Chem import Descriptors, rdMolDescriptors

RDLogger.DisableLog("rdApp.*")


def hill(formula):
    """Hill's order: without carbon every element goes by the alphabet. RDKit puts hydrogen first even then."""
    parts, charge = re.findall(r"([A-Z*][a-z]?)(\d*)", formula), re.search(r"[+-]\d*$", formula)
    if "C" not in dict(parts):
        parts.sort()
    return "".join(a + n for a, n in parts) + (charge[0] if charge else "")


def answer(line):
    written, title = re.fullmatch(r"(\S+)\s*(.*?)\s*", line).groups()
    molecule = Chem.MolFromSmiles(written)
    said = "no such molecule"
    if molecule is not None:
        rings = molecule.GetNumBonds() - molecule.GetNumAtoms() + len(Chem.GetMolFrags(molecule))
        said = f"{hill(rdMolDescriptors.CalcMolFormula(molecule))}, weight {Descriptors.MolWt(molecule):.3f}, rings {rings}"
    return (title + ": " if title else "") + said


if __name__ == "__main__":
    for line in open(sys.argv[1], encoding="utf-8"):
        if line.strip():
            print(answer(line))
