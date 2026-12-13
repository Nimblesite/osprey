// Copyright 2013 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=url_launcher
// osprey: module=Link
// Ported from package:url_launcher (6.3.3) lib/link.dart & lib/src/link.dart.

import 'package:flutter/widgets.dart';
import 'package:go_router/go_router.dart';

typedef FollowLink = void Function();
typedef LinkWidgetBuilder = Widget Function(BuildContext context, FollowLink? followLink);

enum LinkTarget {
  defaultTarget,
  self,
  blank,
}

class Link extends StatelessWidget {
  final Uri? uri;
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
    final targetUri = uri;
    if (targetUri == null) {
      return builder(context, null);
    }
    return builder(context, () {
      GoRouter.of(context).go(targetUri.toString());
    });
  }
}
