import 'package:bookstore/main.dart' as app;
import 'package:bookstore/src/app.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('Bookstore signs in, navigates nested routes, and signs out', (
    tester,
  ) async {
    if (tester.binding is AutomatedTestWidgetsFlutterBinding) {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 850);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      await tester.pumpWidget(const Bookstore());
    } else {
      app.main();
      await tester.pump();
    }
    await tester.pumpAndSettle();
    final signIn = find.widgetWithText(TextButton, 'Sign in');
    expect(signIn, findsOneWidget);
    expect(find.text('Popular'), findsNothing);
    await tester.enterText(find.byType(TextField).at(0), 'reader');
    await tester.enterText(find.byType(TextField).at(1), 'books');
    await tester.pumpAndSettle();
    await tester.ensureVisible(signIn);
    await tester.tap(signIn);
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    const leftHand = 'Left Hand of Darkness';
    const lathe = 'The Lathe of Heaven';
    expect(find.text(leftHand), findsOneWidget);
    expect(find.text(lathe), findsNothing);
    await tester.tap(find.text('All'));
    await tester.pumpAndSettle();
    expect(find.text(lathe), findsOneWidget);
    await tester.tap(find.text(leftHand));
    await tester.pumpAndSettle();
    expect(find.text('View author (Push)'), findsOneWidget);
    await tester.tap(find.text('View author (Push)'));
    await tester.pumpAndSettle();
    expect(find.text('Ursula K. Le Guin'), findsWidgets);
    expect(find.text(lathe), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    expect(find.text('View author (Push)'), findsOneWidget);
    expect(find.text(leftHand), findsNWidgets(2));
    await tester.tap(find.byIcon(Icons.settings));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Show Dialog'));
    await tester.pumpAndSettle();
    expect(find.text('The alert description goes here.'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    await tester.tap(find.text('Sign out'));
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    expect(signIn, findsOneWidget);
    expect(find.text('Sign out'), findsNothing);
  });
}
