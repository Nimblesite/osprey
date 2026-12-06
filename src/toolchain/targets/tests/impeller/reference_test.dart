import 'dart:ui' as ui;
import 'dart:io';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:impeller_frame/divider.dart';

void main() {
  testWidgets('Material divider reference pixels', (tester) async {
    final key = GlobalKey();
    await tester.pumpWidget(
      Directionality(
        textDirection: TextDirection.ltr,
        child: Center(
          child: RepaintBoundary(
            key: key,
            child: SizedBox(
              width: 32,
              height: 32,
              child: ColoredBox(
                color: const Color(0xff000000),
                child: buildDivider(),
              ),
            ),
          ),
        ),
      ),
    );
    final box =
        key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await box.toImage();
      final rgba = (await image.toByteData(
        format: ui.ImageByteFormat.rawRgba,
      ))!;
      for (var y = 0; y < 32; y++) {
        for (var x = 0; x < 32; x++) {
          final on = x >= 3 && x < 27 && y >= 14 && y < 18;
          expect(
            rgba.getUint32((32 * y + x) * 4),
            on ? 0xf44336ff : 0x000000ff,
            reason: 'pixel ($x,$y)',
          );
        }
      }
      await File("divider.rgba").writeAsBytes(
        rgba.buffer.asUint8List(rgba.offsetInBytes, rgba.lengthInBytes),
      );
      image.dispose();
    });
  });
}
