"""Where every line of every game in a PGN file ends, as python-chess plays it. Each line on the side comes where it is
written, the game itself last. Usage: python3 oracle.py PROGRAM (needs `pip install chess`)."""
import sys

import chess.pgn


def ends(node):
    found = []
    while node.variations:
        for side in node.variations[1:]:
            found += ends(side)
        node = node.variations[0]
    return [*found, node.board().fen(en_passant="fen")]


with open(sys.argv[1], encoding="utf-8", errors="replace") as file:
    while game := chess.pgn.read_game(file):
        print("\n".join([str(one) for one in game.errors] or ends(game)))
