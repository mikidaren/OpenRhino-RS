/** An edit intent must never fall through to a new massing template.
 * Without an identity-bound target, even an explicit vector is a manual Move. */
export function asksToMove(prompt: string): boolean {
  const text = prompt.trim();
  if (/\bmove\b/i.test(text)) {
    return /^(?:please\s+)?move\b/i.test(text) ||
      /\b(?:selected|selection|current|objects?|blocks?|instances?)\b/i.test(text);
  }
  return /(?:移动|平移)/.test(text) &&
    (/(?:选中|所选|选择|当前|对象|构件|实例|图块|中间块|[XYZ]轴)/i.test(text.replace(/\s/g, "")) ||
      /^(?:请)?(?:移动|平移)(?:$|\s|\d)/.test(text));
}

export const moveHelp = "本地规划无法绑定移动目标。请先在视口选中对象，再在命令栏输入 Move，依次指定起点和终点。 / Local planning cannot bind the move target. Select the object and use Move with two points in the command bar.";
