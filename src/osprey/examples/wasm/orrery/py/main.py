# osprey: flavor=python
# osprey: namespace=app
# Orrery: the real solar system, in Osprey Native. Press Run, press a planet, or change this file and run it again.
# The planets' positions are worked out from NASA JPL's orbital elements for the day shown.
from orrery import Back, Day, Days, Forward, MomentChosen, Planets, PlayPause, Say, SpeedChosen, Voyage
from ui import Body, Large, Primary, Ui


# The program starts here: a sky from `opening` on, moving at `pace`,
# with `about` and `controls` under it.
def main():
    return showInPage(skyApp(opening(), pace(), about, controls))


# The day the sky opens on, from 1800 to 2050, and how many days pass in a second.
def opening():
    return Day(year=2027, month=1, date=1)


def pace():
    return 30


# What the sky is showing, in words.
def about(sky):
    planet = Planets.named(sky.chosen)
    return Ui.column([
        Ui.styled(Days.words(sky.at), Large, Primary),
        Ui.styled(Say.story(planet, sky.at), Body, Primary),
        Ui.caption(planet.fact),
    ])


def speeds():
    return mapList(Voyage.speeds, lambda days: Ui.choice(f"{days}", Say.pace(days)))


def moments():
    return mapList(Voyage.moments(), lambda m: Ui.choice(m.keyword, m.title))


# Each button and picker sends one of Orrery's typed messages.
def controls(deck):
    return Ui.column([
        Ui.row([
            Ui.button("Pause" if deck.playing else "Play", "", PlayPause),
            Ui.button("Back 30 days", "", Back),
            Ui.button("Forward 30 days", "", Forward),
        ]),
        Ui.row([
            Ui.column([Ui.picker("Speed", speeds(), f"{deck.speed}", SpeedChosen)]),
            Ui.column([Ui.picker("Moment", [Ui.choice("", "Choose a moment")] + moments(), "", MomentChosen)]),
        ]),
    ])
