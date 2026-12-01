# [FLAVOR-DART-FLUTTER-TEST] Resolve the original package graph using Flutter's lockfile.
require 'digest'
require 'fileutils'
require 'json'
require 'open3'
require 'tempfile'
require 'tmpdir'
require 'yaml'

class PinnedFlutterPackages
  def initialize(upstream, revision, cache)
    @git = ['git', '-C', upstream]
    @revision = revision
    @cache = cache
    @locked = YAML.safe_load(git_show('pubspec.lock')).fetch('packages')
    @roots = { 'flutter_upstream_suite' => '.' }
  end

  def resolve(inputs)
    pending = %w[flutter flutter_test] + imported_packages(inputs)
    until pending.empty?
      name = pending.shift
      next if @roots.key?(name)

      abort "Invalid Dart package name: #{name}" unless name.match?(/\A[a-zA-Z_]\w*\z/)
      manifest = install(name)
      pending.concat(YAML.safe_load(manifest).fetch('dependencies', {}).keys)
    end
    write_config
    @roots.values.reject { |root| root == '.' }.each do |root|
      puts Dir.glob("#{root}/lib/**/*.dart")
    end
  end

  private

  def imported_packages(inputs)
    inputs.flat_map do |file|
      File.read(file).scan(/^\s*(?:import|export)\s+['"]package:([a-zA-Z_]\w*)\//).flatten
    end.uniq
  end

  def git_show(file)
    contents, status = Open3.capture2(*@git, 'show', "#{@revision}:#{file}")
    abort "Missing pinned Flutter source: #{file}" unless status.success?
    contents
  end

  def install(name)
    case name
    when 'flutter', 'flutter_test'
      @roots[name] = name
      git_show("packages/#{name}/pubspec.yaml")
    else
      root = "packages/#{name}"
      extract(name, root) unless File.directory?(root)
      @roots[name] = root
      File.read("#{root}/pubspec.yaml")
    end
  end

  def extract(name, root)
    FileUtils.mkdir_p('packages')
    Dir.mktmpdir('.extract-', 'packages') do |temporary|
      scratch = File.join(temporary, 'package')
      Dir.mkdir(scratch)
      entry = @locked[name]
      if entry && entry.fetch('source') == 'hosted'
        install_hosted(name, entry, scratch)
      else
        install_workspace(name, root, scratch)
      end
      File.rename(scratch, root)
    end
  end

  def install_workspace(name, root, scratch)
    tree = name == 'sky_engine' ? 'engine/src/flutter/sky/packages/sky_engine' : root
    statuses = Open3.pipeline(
      [*@git, 'archive', "#{@revision}:#{tree}", 'pubspec.yaml', 'lib'],
      ['tar', '-xf', '-', '-C', scratch]
    )
    abort "Could not extract pinned Flutter package #{name}" unless statuses.all?(&:success?)
  end

  def install_hosted(name, entry, scratch)
    version = entry.fetch('version')
    description = entry.fetch('description')
    digest = description.fetch('sha256')
    unless description['url'] == 'https://pub.dev' && description['name'] == name &&
           version.match?(/\A[\w.+-]+\z/) && digest.match?(/\A[0-9a-f]{64}\z/)
      abort "Invalid lock entry for #{name}"
    end
    archive = verified_archive("#{name}-#{version}", digest)
    system('tar', '-xzf', archive, '-C', scratch, 'pubspec.yaml', 'lib') ||
      abort("Could not extract #{name} #{version}")
  end

  def verified_archive(package, digest)
    FileUtils.mkdir_p(@cache)
    archive = File.join(@cache, "#{package}-#{digest}.tar.gz")
    if File.file?(archive)
      verify_digest(archive, digest, package)
    else
      Tempfile.create(['pub-', '.tar.gz'], @cache) do |temp|
        url = "https://pub.dev/api/archives/#{package}.tar.gz"
        system('curl', '--fail', '--silent', '--show-error', '--location', '--proto', '=https',
               '--max-time', '30', '--output', temp.path, url) || abort("Could not download #{package}")
        verify_digest(temp.path, digest, package)
        File.rename(temp.path, archive)
      end
    end
    archive
  end

  def verify_digest(path, digest, package)
    abort "SHA-256 mismatch for #{package}" unless Digest::SHA256.file(path).hexdigest == digest
  end

  def write_config
    packages = @roots.sort.map do |name, root|
      { name: name, rootUri: "../#{root}/", packageUri: 'lib/' }
    end
    File.write('.dart_tool/package_config.json', JSON.pretty_generate(configVersion: 2, packages: packages))
  end
end

PinnedFlutterPackages.new(*ARGV).resolve($stdin.each_line.map(&:chomp))
