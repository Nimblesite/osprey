// Copyright 2019 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// osprey: namespace=window_size
// osprey: module=WindowSize
// Modified by NIMBLESITE PTY LTD, Australia (c) 2026: ported from flutter-desktop-embedding plugins/window_size/lib/src/screen.dart and lib/src/window_size_utils.dart to Osprey's Dart flavor; every setter below is a no-op stub. Original code Copyright 2019 Google LLC, Apache-2.0.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).

import 'package:flutter/painting.dart';

class Screen {
  final Rect frame;
  final Rect visibleFrame;
  final double scaleFactor;

  const Screen(this.frame, this.visibleFrame, this.scaleFactor);
}

void setWindowTitle(String title) {
  final _ = title;
}

void setWindowMinSize(Size size) {
  final _ = size;
}

void setWindowMaxSize(Size size) {
  final _ = size;
}

void setWindowFrame(Rect frame) {
  final _ = frame;
}

Screen? getCurrentScreen() => const Screen(
  Rect.fromLTWH(0.0, 0.0, 1280.0, 800.0),
  Rect.fromLTWH(0.0, 0.0, 1280.0, 800.0),
  1.0,
);
