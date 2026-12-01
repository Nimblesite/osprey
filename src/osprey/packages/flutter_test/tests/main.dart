// osprey: namespace=flutter_test_tests

import 'test_support.dart';
import 'text_test.dart';
import 'padding_test.dart';
import 'center_test.dart';
import 'sized_box_test.dart';
import 'container_test.dart';
import 'flex_test.dart';
import 'icon_test.dart';
import 'material_app_test.dart';
import 'finders_and_matchers_test.dart';
import 'painting_and_constraints_test.dart';
import 'canvas_and_hittest_test.dart';
import 'apps_e2e_test.dart';
import 'material_card_test.dart';
import 'material_divider_test.dart';
import 'material_buttons_test.dart';
import 'material_fab_test.dart';
import 'material_checkbox_switch_test.dart';
import 'material_list_tile_test.dart';
import 'material_chip_progress_test.dart';
import 'material_scaffold_appbar_test.dart';

List<TestOutcome> _appendGroup(List<TestOutcome> all, List<TestOutcome> group) {
  return foldList(group, all, (results, result) => listAppend(results, result));
}

String _failureDetails(List<TestOutcome> failures) {
  return foldList(failures, '', (details, item) => '$details\nFAIL: ${item.message}');
}

void main() {
  final groups = [
    textTests(),
    paddingTests(),
    centerTests(),
    sizedBoxTests(),
    containerTests(),
    flexTests(),
    iconTests(),
    materialAppTests(),
    findersAndMatchersTests(),
    paintingAndConstraintsTests(),
    canvasAndHitTestTests(),
    appsE2eTests(),
    materialCardTests(),
    materialDividerTests(),
    materialButtonsTests(),
    materialFabTests(),
    materialCheckboxSwitchTests(),
    materialListTileTests(),
    materialChipProgressTests(),
    materialScaffoldAppbarTests(),
  ];
  final results = foldList(groups, [], (all, group) => _appendGroup(all, group));
  final failures = filterList(results, (item) => !item.passed);
  final passed = satSub(length(results), length(failures));
  if (length(failures) == 0) {
    print('PASS: $passed widget tests passed, 0 failed');
  } else {
    print('FAIL: $passed widget tests passed, ${length(failures)} failed${_failureDetails(failures)}');
  }
}
