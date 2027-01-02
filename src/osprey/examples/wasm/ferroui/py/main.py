# osprey: flavor=python
# osprey: namespace=counter
# A counter painted by FerroUI: the view is a list of elements, and each click sends a message to `respond`.
from ferroviews import button, content, margin, onClick, spacing, stackPanel, text, textBlock, title, window


# The program starts here: a count from 0, drawn by `view`, and changed by `respond` at each click.
def main():
    return showInPage(counterApp(0, view, respond))


@union
class Msg:
    class Add:
        pass

    class Reset:
        pass


def view(n):
    return window([title("Osprey on FerroUI")], [
        stackPanel([spacing(12.0), margin("24")], [
            textBlock([text(f"Clicked {n} times")]),
            button([content("Add one"), onClick(Add())], []),
            button([content("Reset"), onClick(Reset())], []),
        ]),
    ])


def respond(msg, n):
    match msg:
        case Add():
            return satAdd(n, 1)
        case Reset():
            return 0
