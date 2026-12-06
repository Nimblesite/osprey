// osprey: namespace=fixture
// osprey: module=DividerFixture

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

Widget buildDivider() => const Center(
  child: Divider(
    height: 16.0,
    thickness: 4.0,
    indent: 3.0,
    endIndent: 5.0,
    color: Colors.red,
  ),
);
