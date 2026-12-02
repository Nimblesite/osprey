// osprey: namespace=url_launcher
// osprey: module=Link

import 'package:flutter/widgets.dart';

/// Flutter `url_launcher` Link widget, ported from
/// `packages/url_launcher/url_launcher/lib/link.dart`.

/// Signature for a callback that follows a `Link`, ported from
/// `packages/url_launcher/url_launcher_platform_interface/lib/link.dart`.
typedef FollowLink = void Function();

/// Signature for a builder that constructs the child of a `Link`, ported from
/// `packages/url_launcher/url_launcher_platform_interface/lib/link.dart`.
typedef LinkWidgetBuilder = Widget Function(BuildContext context, FollowLink? followLink);

/// Defines where a `Link` should be opened, ported from
/// `packages/url_launcher/url_launcher_platform_interface/lib/link.dart`.
enum LinkTarget {
  defaultTarget,
  self,
  blank,
}

/// A widget that renders a link that navigates to [uri] when activated, ported
/// from `packages/url_launcher/url_launcher/lib/src/link.dart`.
class Link extends StatelessWidget {
  final Object? uri;
  final LinkTarget target;
  final LinkWidgetBuilder builder;

  const Link({
    super.key,
    required this.uri,
    this.target = LinkTarget.defaultTarget,
    required this.builder,
  });

  @override
  Widget build(BuildContext context) {
    return builder(context, () {});
  }
}
