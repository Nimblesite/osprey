// osprey: namespace=flutter_test_tests

// Runs Flutter's own widget tests, copied unchanged from
// flutter/flutter packages/flutter/test, as `flutter test` bundles them:
// one entry that calls each test file's `main`.

import 'material/app_bar_test.dart' as app_bar_test;
import 'material/app_test.dart' as app_test;
import 'material/card_test.dart' as card_test;
import 'material/checkbox_test.dart' as checkbox_test;
import 'material/chip_test.dart' as chip_test;
import 'material/divider_test.dart' as divider_test;
import 'material/elevated_button_test.dart' as elevated_button_test;
import 'material/floating_action_button_test.dart' as floating_action_button_test;
import 'material/icon_button_test.dart' as icon_button_test;
import 'material/list_tile_test.dart' as list_tile_test;
import 'material/outlined_button_test.dart' as outlined_button_test;
import 'material/progress_indicator_test.dart' as progress_indicator_test;
import 'material/scaffold_test.dart' as scaffold_test;
import 'material/switch_test.dart' as switch_test;
import 'material/text_button_test.dart' as text_button_test;
import 'material/dialog_test.dart' as dialog_test;
import 'material/text_field_test.dart' as text_field_test;
import 'material/bottom_navigation_bar_test.dart' as bottom_navigation_bar_test;
import 'material/navigation_rail_test.dart' as navigation_rail_test;
import 'material/drawer_test.dart' as drawer_test;
import 'widgets/center_test.dart' as center_test;
import 'widgets/container_test.dart' as container_test;
import 'widgets/flex_test.dart' as flex_test;
import 'widgets/icon_test.dart' as icon_test;
import 'widgets/sized_box_test.dart' as sized_box_test;
import 'widgets/text_test.dart' as text_test;

void main() {
  app_bar_test.main();
  app_test.main();
  card_test.main();
  checkbox_test.main();
  chip_test.main();
  divider_test.main();
  elevated_button_test.main();
  floating_action_button_test.main();
  icon_button_test.main();
  list_tile_test.main();
  outlined_button_test.main();
  progress_indicator_test.main();
  scaffold_test.main();
  switch_test.main();
  text_button_test.main();
  dialog_test.main();
  text_field_test.main();
  bottom_navigation_bar_test.main();
  navigation_rail_test.main();
  drawer_test.main();
  center_test.main();
  container_test.main();
  flex_test.main();
  icon_test.main();
  sized_box_test.main();
  text_test.main();
}
