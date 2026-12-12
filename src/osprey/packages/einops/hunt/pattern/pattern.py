# osprey: flavor=python
"""Hunt driver: einops pattern parsing and recipe resolution on one symbolic
pattern line from stdin. `Parsing.parse` and `Recipe.prepare` and
`Reconstruct.reconstruct`
run on the raw bytes, so KLEE explores every identifier, anonymous length,
composition, ellipsis and error path the parser has.
"""
from testing import Check
from einops.Parsing import parse
from einops.Recipe import prepare
from einops.Reconstruct import reconstruct



def read_line():
    match input():
        case Some(value=s):
            return s
        case None:
            return ""


def run():
    pattern = read_line()
    match parse(pattern, False, False):
        case Failure(error=_):
            print("parse-error")
        case Success(value=_):
            print("parsed")
    match prepare(pattern, "rearrange", [], 4):
        case Failure(error=_):
            print("prepare-error")
        case Success(value=value):
            match reconstruct(value, [2, 3, 4, 5], []):
                case Failure(error=_):
                    print("reconstruct-error")
                case Success(value=_):
                    print("cooked")


def main():
    match attempt(run):
        case Success(_):
            pass
        case Failure(_):
            pass
