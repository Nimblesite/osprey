import 'dart:ffi';
import 'dart:ui';

typedef RectSink = Int64 Function(Double, Double, Double, Double, Int64);
typedef Draw = Int64 Function(Pointer<NativeFunction<RectSink>>);

void main() {
  if (!ImageFilter.isShaderFilterSupported)
    throw StateError('Impeller is inactive');
  final draw = DynamicLibrary.open('Frameworks/libOspreyFrame.dylib')
      .lookupFunction<Draw, int Function(Pointer<NativeFunction<RectSink>>)>(
        'osprey_draw',
      );
  final dispatcher = PlatformDispatcher.instance;
  dispatcher.onMetricsChanged = dispatcher.scheduleFrame;
  dispatcher.onBeginFrame = (_) {
    final view = dispatcher.views.first;
    final recorder = PictureRecorder();
    final canvas = Canvas(recorder)
      ..drawColor(const Color(0xff000000), BlendMode.src);
    final side = view.physicalSize.shortestSide / 2;
    canvas.translate(
      (view.physicalSize.width - side) / 2,
      (view.physicalSize.height - side) / 2,
    );
    canvas.scale(side / 32);
    final sink = NativeCallable<RectSink>.isolateLocal((
      double x,
      double y,
      double w,
      double h,
      int color,
    ) {
      canvas.drawRect(Rect.fromLTWH(x, y, w, h), Paint()..color = Color(color));
      return 1;
    }, exceptionalReturn: -1);
    late int count;
    try {
      count = draw(sink.nativeFunction);
    } finally {
      sink.close();
    }
    if (count != 1) throw StateError('Osprey returned $count');
    final picture = recorder.endRecording();
    final scene = (SceneBuilder()..addPicture(Offset.zero, picture)).build();
    view.render(scene);
    scene.dispose();
    picture.dispose();
  };
  dispatcher.scheduleFrame();
}
