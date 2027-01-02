// osprey: flavor=dart

// The package manager's install: one install, a real disk and three test
// doubles. The Playground has this program in every flavor.
sealed class Answer {}

class Done extends Answer {
  final String text;
  Done(this.text);
}

class Failed extends Answer {
  final String message;
  Failed(this.message);
}

abstract class Files {
  Answer read(String path);
  Answer write(String path, String text);
}

String commitLock(Files files, String previous, String lock) =>
    switch (files.write('osprey.lock', lock)) {
      Done() => 'installed',
      Failed(message: final message) => switch (files.write('osprey.toml', previous)) {
          Done() => 'rolled back: $message',
          Failed(message: final second) => 'manifest left changed: $second',
        },
    };

String replaceManifest(Files files, String previous, String manifest, String lock) =>
    switch (files.write('osprey.toml', manifest)) {
      Done() => commitLock(files, previous, lock),
      Failed(message: final message) => 'manifest not written: $message',
    };

String install(Files files, String manifest, String lock) => switch (files.read('osprey.toml')) {
      Done(text: final previous) => replaceManifest(files, previous, manifest, lock),
      Failed(message: final message) => 'no manifest: $message',
    };

// Test doubles: canned disks, no files touched.
class HealthyDisk extends Files {
  @override
  Answer read(String path) => Done('version = 1');
  @override
  Answer write(String path, String text) => Done(text);
}

class FullDisk extends Files {
  @override
  Answer read(String path) => Done('version = 1');
  @override
  Answer write(String path, String text) => path == 'osprey.lock' ? Failed('disk full') : Done(text);
}

class ReadOnlyDisk extends Files {
  @override
  Answer read(String path) => Done('version = 1');
  @override
  Answer write(String path, String text) => Failed('read-only');
}

String upgrade(Files files) => install(files, 'version = 2', 'locked');

void main() {
  test('a healthy disk installs', () => expect(upgrade(HealthyDisk()), 'installed'));
  test('a full disk rolls the manifest back', () => expect(upgrade(FullDisk()), 'rolled back: disk full'));
  test('a read-only disk changes nothing', () => expect(upgrade(ReadOnlyDisk()), 'manifest not written: read-only'));
}
