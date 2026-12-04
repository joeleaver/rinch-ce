; Jinja highlighting for rinch-code-editor.
;
; Adapted from queries/highlights.scm of tree-sitter-jinja v0.13.1
; (https://github.com/cathaysia/tree-sitter-jinja, commit f46e979), licensed
; under the Apache License, Version 2.0
; (http://www.apache.org/licenses/LICENSE-2.0). Changes from upstream:
;
; - Dropped the `@spell` and `@nospell` captures. They are Neovim spell-check
;   markers, not styles; here every capture paints, and a second capture on the
;   same node would paint over the first in the theme's default colour.
; - Dropped `(raw_body) @markup.raw.block`: the body of `{% raw %}` is the
;   template's output text, highlighted as HTML by the injected layer like any
;   other text between tags.
; - Object members are `@property`, the scope the editor's themes colour
;   members with (upstream `@variable.member`), and `none` is
;   `@constant.builtin`.
; - Dropped a duplicated `(endtrans_statement)`.
;
; The HTML between tags is not highlighted here: the highlighter parses it as
; one HTML document across every `content` and `raw_body` node (see the syntax
; crate's `ts::injection` module).

[
  "{{"
  "{{-"
  "{{+"
  "+}}"
  "-}}"
  "}}"
  "{%"
  "{%-"
  "{%+"
  "+%}"
  "-%}"
  "%}"
] @keyword.directive

(string_literal) @string

(number_literal) @number

(float_literal) @number.float

(boolean_literal) @boolean

(null_literal) @constant.builtin

"defined" @constant

(comment) @comment

[
  ","
  "."
  ":"
] @punctuation.delimiter

[
  (attribute_ignore)
  (attribute_context)
  "recursive"
] @attribute.builtin

[
  "("
  ")"
  "["
  "]"
  "<"
  ">"
] @punctuation.bracket

(binary_operator) @operator

[
  "block"
  "with"
  "filter"
  "macro"
  "set"
  "trans"
  "pluralize"
  "autoescape"
  "required"
] @keyword

[
  (endtrans_statement)
  (endblock_statement)
  (endwith_statement)
  (endfilter_statement)
  (endmacro_statement)
  (endcall_statement)
  (endset_statement)
  (endautoescape_statement)
] @keyword

(do_statement
  "do" @keyword)

[
  "include"
  "import"
  "from"
  "extends"
  "as"
] @keyword.import

(import_statement
  (identifier) @variable)

(import_as
  (identifier) @variable)

[
  "if"
  (else_statement)
  (endif_statement)
  (elif_block)
] @keyword.conditional

[
  "for"
  "in"
  "continue"
  "break"
  (endfor_statement)
] @keyword.repeat

"call" @function.call

(function_call
  (identifier) @function.call)

(arg
  (identifier) @variable.parameter)

(arg
  (expression
    (binary_expression
      (unary_expression
        (primary_expression
          (identifier) @variable.parameter)))))

(primary_expression
  "."
  (identifier) @property)

(assignment_expression
  "."
  (identifier)+ @property)

(inline_trans
  "_" @function.builtin)

"debug" @function.builtin

(raw_start) @keyword

(raw_end) @keyword

(builtin_test
  [
    "boolean"
    "even"
    "in"
    "mapping"
    "sequence"
    "callable"
    "integer"
    "ne"
    "string"
    "defined"
    "filter"
    "iterable"
    "none"
    "test"
    "divisibleby"
    "float"
    "le"
    "number"
    "eq"
    "ge"
    "lower"
    "odd"
    "undefined"
    "escaped"
    "gt"
    "lt"
    "sameas"
    "upper"
  ] @keyword.operator)
