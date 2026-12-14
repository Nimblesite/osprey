; Syntax highlighting for Osprey — replaces the TextMate (vscode-extension) and
; Monaco/Monarch (website playground) grammars with one canonical source.
; Capture names follow the tree-sitter highlight convention.

; --- Comments, contracts & directives ---
(line_comment) @comment
((line_comment) @attribute
  (#match? @attribute "^//\\s*@(law|demands|requires|ensures|recommends|decreases|invariant|type|opaque|reveal|broadcast_group|broadcast|use_group|trigger|coinductive|assert|calc|spec|proof|lemma|ghost|tracked|protocol|bound)\\b"))
((line_comment) @preproc
  (#match? @preproc "^//\\s*osprey:\\s*[a-z]+="))
(doc_comment) @comment.documentation
(inner_doc_comment) @comment.documentation

; --- Literals ---
(integer) @number
(float) @number
(boolean) @constant.builtin
(string) @string
(string_content) @string
(escape_sequence) @string.escape
(interpolated_string "\"" @string)
(interpolation "${" @punctuation.special "}" @punctuation.special)

; --- Keywords ---
[
  "let" "mut" "fn" "extern" "type" "module" "import"
  "namespace" "signature" "export" "opaque" "state" "as" "extra"
  "effect" "perform" "handle" "handler" "return" "finally" "mask" "instance" "in"
  "match" "select" "where" "if" "else" "use"
] @keyword

[
  "spawn" "yield" "await" "send" "recv" "try"
] @keyword.control

; --- Operators ---
[
  "=" "->" "=>" "<-" "|>" "?" "?:" ":" "::"
  "==" "!=" "<" ">" "<=" ">=" "&&" "||" "!" "%"
  "+" "-" "*" "/"
] @operator

; --- Punctuation ---
[ "(" ")" "{" "}" "[" "]" ] @punctuation.bracket
[ "," "." ";" ] @punctuation.delimiter
(union_type "|" @punctuation.delimiter)
(effect_set "|" @punctuation.delimiter)
(lambda_expression "|" @punctuation.delimiter)
(or_pattern "|" @operator)

; --- Declarations & names ---
(function_declaration name: (identifier) @function)
(extern_declaration name: (identifier) @function)
(parameter name: (identifier) @variable.parameter)
(extern_parameter name: (identifier) @variable.parameter)
(let_declaration name: (identifier) @variable)
(effect_declaration name: (identifier) @type)
(operation_declaration name: (identifier) @function.method)
(namespace_declaration name: (namespace_name (identifier) @namespace))
(namespace_declaration name: (namespace_name (string) @string.special))
(module_declaration path: (symbol_path (identifier) @namespace))
(signature_declaration name: (identifier) @type)
(signature_module path: (symbol_path (identifier) @namespace))
(qualified_path (identifier) @namespace)

; --- Types ---
(type_declaration name: (identifier) @type)
(type_identifier (identifier) @type)
(generic_type name: (identifier) @type)
(array_type name: (identifier) @type)
(variant name: (identifier) @constructor)
(type_constructor name: (identifier) @type)
(type_parameter name: (identifier) @type.parameter)

; --- Effects ---
(effect_ref name: (identifier) @type)
(perform_expression effect: (identifier) @type operation: (identifier) @function.method)
(handler_expression effect: (identifier) @type)
(handler_value_expression effect: (identifier) @type)
(handler_arm operation: (identifier) @function.method)
(handler_return parameter: (identifier) @variable.parameter)

; --- Calls & fields ---
(call_expression (identifier) @function.call)
(named_argument name: (identifier) @variable.parameter)
(field_assignment name: (identifier) @property)
(field_declaration name: (identifier) @property)

; --- Patterns ---
(pattern name: (identifier) @constructor)
"_" @variable.builtin

; --- Variable references (fallback) ---
(primary_expression (identifier) @variable)
