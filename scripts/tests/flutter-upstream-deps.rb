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
    @excludes = load_excludes(ENV['FLUTTER_EXCLUDE_FILES'].to_s)
    @includes = load_excludes(ENV['FLUTTER_INCLUDE_FILES'].to_s)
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
    if !@excludes.empty? || ENV['FLUTTER_SCOPE'] == 'reachable'
      reachable_files(inputs).each { |path| puts path }
    else
      @roots.values.reject { |root| root == '.' }.each do |root|
        puts Dir.glob("#{root}/lib/**/*.dart")
      end
    end
  end

  private

  def load_excludes(spec)
    return [] if spec.empty?

    raw = File.file?(spec) ? File.readlines(spec) : spec.split(',')
    raw.map { |line| line.sub(/#.*/, '').strip }.reject(&:empty?)
  end

  def excluded?(path)
    return false if @includes.any? { |prefix| path == prefix || path.start_with?(prefix) }

    @excludes.any? { |prefix| path == prefix || path.start_with?(prefix) }
  end

  def resolve_uri(from_file, uri)
    return nil if uri.start_with?('dart:')

    if uri.start_with?('package:')
      pkg, rest = uri.delete_prefix('package:').split('/', 2)
      root = @roots[pkg]
      return nil unless root && rest

      path = "#{root}/lib/#{rest}"
      File.file?(path) ? path : nil
    else
      resolved = File.expand_path(uri, File.dirname(from_file))
      rel = resolved.delete_prefix("#{Dir.pwd}/")
      File.file?(rel) ? rel : nil
    end
  end

  def reachable_files(inputs)
    visited = {}
    package_files = []
    queue = inputs.dup
    until queue.empty?
      file = queue.shift
      next if visited[file] || !File.file?(file)

      visited[file] = true
      package_files << file unless file.start_with?('lib/')
      src = File.read(file)
      modified = false
      rewritten = src.gsub(/^(\s*(?:import|export|part)\s+['"])([^'"]+)(['"][^;]*;)/) do |match|
        prefix, uri, suffix = Regexp.last_match[1], Regexp.last_match[2], Regexp.last_match[3]
        target = resolve_uri(file, uri)
        if target && excluded?(target)
          modified = true
          match.gsub(/^/, '// excluded: ')
        else
          queue << target if target && !visited[target]
          match
        end
      end
      File.write(file, rewritten) if modified && !file.start_with?('lib/')
    end
    package_files.sort.uniq
  end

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
