// osprey: flavor=dart
// osprey: namespace=app
// Orrery: the real solar system, in Osprey Native. Press Run, press a planet, or change this file and run it again.
// The planets' positions are worked out from NASA JPL's orbital elements for the day shown.
import 'package:orrery/days.dart' as Days;
import 'package:orrery/planets.dart' as Planets;
import 'package:orrery/say.dart' as Say;
import 'package:orrery/voyage.dart' as Voyage;
import 'package:ui/ui.dart' as Ui;
import 'names.dart' as Names;

// The program starts here: a sky from `opening` on, moving at `pace`,
// with `about` and `controls` under it.
void main() => showInPage(skyApp(opening(), pace(), about, controls));

// The day the sky opens on, from 1800 to 2050, and how many days pass in a second.
opening() => Names.day(2027, 1, 1);
int pace() => 30;

// What the sky is showing, in words.
about(sky) {
  final planet = Planets.named(sky.chosen);
  return Ui.column([
    Ui.styled(Days.words(sky.at), Names.large, Names.primary),
    Ui.styled(Say.story(planet, sky.at), Names.body, Names.primary),
    Ui.caption(planet.fact),
  ]);
}

speeds() => mapList(Voyage.speeds, (days) => Ui.choice(toString(days), Say.pace(days)));

moments() => mapList(Voyage.moments(), (m) => Ui.choice(m.keyword, m.title));

// Each button and picker sends one of Orrery's typed messages.
controls(deck) => Ui.column([
  Ui.row([
    Ui.button(deck.playing ? 'Pause' : 'Play', '', Names.playPause),
    Ui.button('Back 30 days', '', Names.back),
    Ui.button('Forward 30 days', '', Names.forward),
  ]),
  Ui.row([
    Ui.column([Ui.picker('Speed', speeds(), toString(deck.speed), Names.speedChosen)]),
    Ui.column([Ui.picker('Moment', [Ui.choice('', 'Choose a moment'), ...moments()], '', Names.momentChosen)]),
  ]),
]);
