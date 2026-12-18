// Emits Roslyn's C# syntax tree as typeDiagram from Syntax.xml, the file Roslyn
// generates its own syntax classes from, at the exact commit of the SDK's compiler,
// then verifies it against that compiler: by reflection, every public syntax class
// and child property must be declared; by parsing real C# with it, every node must be
// a declared type held by a field that accepts it, and every dropped token must be
// one the grammar fixes (one kind, or one kind per node kind).
// Usage: dotnet run -- <Syntax.xml> <dir of .cs files> <out.td>
using System.Reflection;
using System.Xml.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

var (xmlPath, corpus, outPath) = (args[0], args[1], args[2]);
var model = Model.Load(XDocument.Load(xmlPath));
File.WriteAllText(outPath, Emit.Render(model, typeof(CSharpSyntaxNode).Assembly));
var (files, nodes) = Verify.Run(model, corpus);
Console.WriteLine($"csharp: {model.Nodes.Count} syntax classes; verified {nodes} nodes from {files} files");

record Field(string Name, string Type, bool Optional, List<string> Kinds);
record Node(string Name, string? Base, bool Concrete, List<string> Kinds, List<Field> Fields);

static class Model
{
    public static List<Node> Nodes = [];
    public static Dictionary<string, Node> ByName = [];

    public static (List<Node> Nodes, Dictionary<string, Node> ByName) Load(XDocument doc)
    {
        Nodes = doc.Root!.Elements().Where(e => e.Name.LocalName is "Node" or "AbstractNode" or "PredefinedNode").Select(Read).ToList();
        ByName = Nodes.ToDictionary(n => n.Name);
        return (Nodes, ByName);
    }

    static Node Read(XElement e) => new(
        (string)e.Attribute("Name")!, (string?)e.Attribute("Base"), e.Name.LocalName == "Node",
        e.Elements("Kind").Select(k => (string)k.Attribute("Name")!).ToList(),
        e.Descendants("Field").Select(f => new Field(
            (string)f.Attribute("Name")!, (string)f.Attribute("Type")!,
            (string?)f.Attribute("Optional") == "true" || f.Ancestors("Choice").Any(),
            f.Elements("Kind").Select(k => (string)k.Attribute("Name")!).ToList())).ToList());

    // Fields of a node with those of its abstract bases, the node's own overriding.
    public static List<Field> AllFields(Node n)
    {
        var inherited = n.Base != null && ByName.TryGetValue(n.Base, out var b) ? AllFields(b) : [];
        return inherited.Where(f => n.Fields.All(o => o.Name != f.Name)).Concat(n.Fields).ToList();
    }

    public static IEnumerable<Node> Subs(Node n) => Nodes.Where(s => s.Base == n.Name);

    // A token field whose kind the grammar fixes: one kind, or one per kind of its node.
    public static bool Fixed(Node n, Field f) => f.Type == "SyntaxToken" && !f.Optional &&
        (f.Kinds.Count == 1 || (n.Kinds.Count > 1 && f.Kinds.Count == n.Kinds.Count));
}

static class Emit
{
    static readonly HashSet<string> Keywords = ["type", "union", "untagged", "alias", "function", "async", "typeDiagram"];
    static string Id(string s) => Keywords.Contains(s) ? s + "_" : s;
    static string Camel(string s) => Id(char.ToLowerInvariant(s[0]) + s[1..]);
    static readonly List<string> Extra = [];

    public static string Type(Node n, Field f)
    {
        if (f.Type == "SyntaxToken" && f.Kinds.Count > 1) return Wrap(KindUnion(n.Name + f.Name, f.Kinds), f.Optional);
        var t = f.Type.Replace("SeparatedSyntaxList<", "List<").Replace("SyntaxList<", "List<")
            .Replace("SyntaxTokenList", "List<SyntaxToken>").Replace("SyntaxNodeOrTokenList", "List<CSharpSyntaxNode>");
        return Wrap(t == "bool" ? "Bool" : t, f.Optional);
    }

    static string Wrap(string t, bool optional) => optional ? $"Option<{t}>" : t;

    static string KindUnion(string name, List<string> kinds)
    {
        Extra.Add($"union {name} {{\n{string.Join("\n", kinds.Select(k => "  " + k))}\n}}");
        return name;
    }

    static string Decl(Node n)
    {
        var subs = Model.Subs(n).ToList();
        if (!n.Concrete && subs.Count > 0)
            return $"union {n.Name} {{\n{string.Join("\n", subs.Select(s => $"  {s.Name} {{ _0: {s.Name} }}"))}\n}}";
        var kind = n.Kinds.Count > 1 ? [$"  kind: {KindUnion(n.Name + "Kind", n.Kinds)}"] : new List<string>();
        var fields = Model.AllFields(n).Where(f => !Model.Fixed(n, f)).Select(f => $"  {Camel(f.Name)}: {Type(n, f)}");
        return $"type {n.Name} {{\n{string.Join("\n", kind.Concat(fields))}\n}}";
    }

    public static string Render((List<Node> Nodes, Dictionary<string, Node> ByName) model, Assembly roslyn)
    {
        var version = roslyn.GetCustomAttribute<AssemblyInformationalVersionAttribute>()!.InformationalVersion;
        var decls = model.Nodes.Where(n => n.Name != "SyntaxToken").Select(Decl).ToList();
        var header = new[] {
            $"# Roslyn {version} C# syntax tree, from the Syntax.xml it is generated from.",
            "# Source: https://github.com/dotnet/dotnet/blob/" + version.Split('+')[1] + "/src/roslyn/src/Compilers/CSharp/Portable/Syntax/Syntax.xml",
            "# (MIT, Copyright (c) .NET Foundation and Contributors). Tokens the grammar fixes are left out.",
            "# Generated; do not edit.",
            "typeDiagram", "",
            "# An identifier, literal or keyword token; its text.",
            "alias SyntaxToken = String" };
        return string.Join("\n", header) + "\n\n" + string.Join("\n\n", decls.Concat(Extra)) + "\n";
    }
}

static class Verify
{
    static readonly HashSet<string> Failures = [];
    // Undeclared public properties: each must prove, on every node, to return a declared child.
    public static readonly Dictionary<(string Type, string Prop), int> Accessors = [];
    static readonly Dictionary<(string, string), Dictionary<SyntaxKind, SyntaxKind>> FixedPairs = [];

    public static (int, long) Run((List<Node> Nodes, Dictionary<string, Node> ByName) model, string corpus)
    {
        Reflect(model.ByName);
        var files = Directory.EnumerateFiles(corpus, "*.cs", SearchOption.AllDirectories).ToList();
        long count = 0;
        foreach (var path in files)
            foreach (var node in CSharpSyntaxTree.ParseText(File.ReadAllText(path)).GetRoot().DescendantNodesAndSelf(descendIntoTrivia: true))
            {
                count++;
                Check(node, model.ByName);
            }
        foreach (var ((t, p), seen) in Accessors.Where(a => a.Value == 0)) Failures.Add($"{t}.{p}: undeclared and never seen on a parsed node, so unproven");
        Console.WriteLine("csharp: accessors proven to return a declared child: " + string.Join(", ", Accessors.Keys.Select(k => $"{k.Type}.{k.Prop}")));
        if (Failures.Count > 0) { Console.WriteLine(string.Join("\n", Failures.Take(40))); Environment.Exit(1); }
        return (files.Count, count);
    }

    static bool IsSyntax(Type t) => typeof(SyntaxNode).IsAssignableFrom(t) || t == typeof(SyntaxToken) || t == typeof(SyntaxTokenList)
        || (t.IsGenericType && t.GetGenericTypeDefinition() is var g && (g == typeof(SyntaxList<>) || g == typeof(SeparatedSyntaxList<>)));

    // Every public syntax class and every syntax-valued property on it is in Syntax.xml.
    static void Reflect(Dictionary<string, Node> byName)
    {
        foreach (var t in typeof(CSharpSyntaxNode).Assembly.GetExportedTypes().Where(t => typeof(CSharpSyntaxNode).IsAssignableFrom(t)))
        {
            if (!byName.TryGetValue(t.Name, out var n)) { Failures.Add($"{t.Name} is not in Syntax.xml"); continue; }
            if (n.Base != null && t.BaseType!.Name != n.Base) Failures.Add($"{t.Name} derives from {t.BaseType.Name}, Syntax.xml says {n.Base}");
            if (t.IsAbstract) continue;
            var fields = Model.AllFields(n).Select(f => f.Name).ToHashSet();
            foreach (var p in t.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => IsSyntax(p.PropertyType) && p.DeclaringType != typeof(SyntaxNode) && p.DeclaringType != typeof(CSharpSyntaxNode)))
                if (!fields.Contains(p.Name) && p.GetCustomAttribute<ObsoleteAttribute>() == null && !Derived(n, p.Name)) Accessors.Add((t.Name, p.Name), 0);
        }
    }

    // Convenience accessors Roslyn adds by hand (e.g. Arity) are not children; a property is
    // a child only if Syntax.xml declares it somewhere.
    static bool Derived(Node n, string prop) => !Model.Nodes.Any(x => x.Fields.Any(f => f.Name == prop));

    static void Check(SyntaxNode node, Dictionary<string, Node> byName)
    {
        var typeName = node.GetType().Name;
        if (!byName.TryGetValue(typeName, out var n) || !n.Concrete) { Failures.Add($"{typeName} is not a declared node"); return; }
        if (n.Kinds.Count > 0 && !n.Kinds.Contains(node.Kind().ToString())) Failures.Add($"{typeName} has undeclared kind {node.Kind()}");
        var values = Model.AllFields(n).Select(f => node.GetType().GetProperty(f.Name)!.GetValue(node)).ToList();
        foreach (var (f, v) in Model.AllFields(n).Zip(values)) CheckField(node, n, f, v);
        foreach (var ((t, prop), _) in Accessors.Where(a => a.Key.Type == typeName).ToList())
        {
            var v = node.GetType().GetProperty(prop)!.GetValue(node);
            // A view returns a declared child, or (ShebangDirectiveTriviaSyntax.Content) the
            // leading trivia of a declared token re-read as a token.
            if (v == null || values.Any(d => Equals(d, v) || (d is SyntaxNode dn && ReferenceEquals(dn, v))
                || (d is SyntaxToken dt && v is SyntaxToken vt && dt.LeadingTrivia.ToString() == vt.Text))) Accessors[(t, prop)]++;
            else Failures.Add($"{t}.{prop} returns something no declared field holds");
        }
    }

    static void CheckField(SyntaxNode node, Node n, Field f, object? value)
    {
        if (value is SyntaxToken tok) CheckToken(node, n, f, tok);
        else if (value is SyntaxNode child) Accept(n, f, child);
        else if (value == null && !f.Optional) Failures.Add($"{n.Name}.{f.Name} is null but not optional");
        else if (value is System.Collections.IEnumerable list && value is not string)
            foreach (var item in list) if (item is SyntaxNode c) Accept(n, f, c);
    }

    static void CheckToken(SyntaxNode node, Node n, Field f, SyntaxToken tok)
    {
        if (tok.IsKind(SyntaxKind.None) || tok.IsMissing) { if (!f.Optional && !tok.IsMissing) Failures.Add($"{n.Name}.{f.Name} absent but not optional"); return; }
        if (f.Kinds.Count > 0 && !f.Kinds.Contains(tok.Kind().ToString())) Failures.Add($"{n.Name}.{f.Name} has undeclared token {tok.Kind()}");
        if (!Model.Fixed(n, f)) return;
        var pairs = FixedPairs.TryGetValue((n.Name, f.Name), out var p) ? p : FixedPairs[(n.Name, f.Name)] = [];
        var key = f.Kinds.Count == 1 ? SyntaxKind.None : node.Kind();
        if (pairs.TryGetValue(key, out var seen) && seen != tok.Kind()) Failures.Add($"{n.Name}.{f.Name} dropped as fixed but varies: {seen} and {tok.Kind()} for {key}");
        pairs[key] = tok.Kind();
    }

    static void Accept(Node n, Field f, SyntaxNode child)
    {
        var declared = f.Type.Replace("SeparatedSyntaxList<", "").Replace("SyntaxList<", "").TrimEnd('>');
        if (declared == "SyntaxNodeOrTokenList" || declared == "CSharpSyntaxNode") return;
        for (var t = child.GetType(); t != null; t = t.BaseType) if (t.Name == declared) return;
        Failures.Add($"{n.Name}.{f.Name}: {declared} does not accept {child.GetType().Name}");
    }
}
