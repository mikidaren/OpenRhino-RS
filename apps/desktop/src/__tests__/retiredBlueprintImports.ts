import ts from "typescript";

/** Frozen until the behavior fixtures migrate; not authorised for runtime use. */
const retired = /(?:^|\/)(?:localEval|v9Eval)(?:\.[cm]?[jt]sx?)?$/;
const knownLegacyEdge = "src/core/blueprint/localEval.ts";
function literal(node: ts.Node | undefined): string | undefined {
  if (node && ts.isStringLiteralLike(node)) return node.text;
  if (node && ts.isParenthesizedExpression(node)) return literal(node.expression);
  if (node && ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const first = literal(node.left), second = literal(node.right);
    if (first !== undefined && second !== undefined) return first + second;
  }
}

export function retiredBlueprintImports(path: string, source: string): { line: number; specifier: string }[] {
  const ast = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, false);
  const violations: { line: number; specifier: string }[] = [];
  const check = (arg: ts.Node | undefined) => {
    const specifier = literal(arg);
    const target = specifier?.replace(/\\/g, "/").split(/[?#]/, 1)[0];
    if (specifier === undefined || !target || !retired.test(target)) return;
    if (path === knownLegacyEdge && specifier === "./v9Eval") return;
    const line = ast.getLineAndCharacterOfPosition(arg!.getStart(ast)).line + 1;
    violations.push({ line, specifier });
  };
  const visit = (node: ts.Node) => {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) check(node.moduleSpecifier);
    if (ts.isExternalModuleReference(node)) check(node.expression);
    if (ts.isImportTypeNode(node) && ts.isLiteralTypeNode(node.argument)) check(node.argument.literal);
    if (ts.isCallExpression(node)) {
      const fn = node.expression;
      if (fn.kind === ts.SyntaxKind.ImportKeyword ||
          (ts.isIdentifier(fn) && fn.text === "require") ||
          (ts.isPropertyAccessExpression(fn) && ts.isIdentifier(fn.expression) &&
           fn.expression.text === "require" && fn.name.text === "resolve")) check(node.arguments[0]);
    }
    if (ts.isNewExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "URL") check(node.arguments?.[0]);
    ts.forEachChild(node, visit);
  };
  visit(ast);
  return violations;
}

/** Uses TypeScript's Node host instead of adding Node types to the app config. */
export function retiredBlueprintTree(sourceRoot: URL): string[] {
  const dir = decodeURIComponent(sourceRoot.pathname).replace(/^\/(?=[a-z]:\/)/i, "");
  const root = dir.endsWith("/") ? dir : dir + "/";
  if (!ts.sys.fileExists(root + 'App.tsx')) throw Error('Cannot locate source tree');
  const leaks: string[] = [];
  for (const path of ts.sys.readDirectory(root, [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"])) {
    const relative = path.slice(root.length).replace(/\\/g, "/");
    if (relative.split("/").includes("__tests__") || /\.(?:test|spec)\./.test(relative)) continue;
    const file = "src/" + relative;
    const text = ts.sys.readFile(path);
    if (text === undefined) throw Error("Cannot audit filesystem source: " + file);
    for (const {line,specifier} of retiredBlueprintImports(file,text)) leaks.push(file+":"+line+" → "+specifier);
  }
  return leaks.sort();
}
