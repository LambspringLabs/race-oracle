export function element(tag, className = "", text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

export const count = board => board.reduce((n, v) => n + v, 0);
export const pips = board => board.reduce((n, v, i) => n + v * (i + 1), 0);
export const distances = board => board.map((n, i) => String(i + 1).repeat(n)).join("") || "Off";
export const checkers = n => n + (n === 1 ? " checker" : " checkers");
export const pipLabel = board => pips(board) + (pips(board) === 1 ? " pip" : " pips");

function die(value) {
  const faces = ["", "5", "19", "159", "1379", "13579", "134679"];
  const square = element("span", "die");
  square.setAttribute("aria-hidden", "true");
  for (let k = 1; k <= 9; ++k) {
    square.append(element("i", faces[value].includes(String(k)) ? "spot" : ""));
  }
  return square;
}

function rail(side, board, isPreview) {
  const row = element("div", "rail " + side);
  const name = side === "us" ? (isPreview ? "You · After play" : "You") : "Opponent";
  row.append(element("strong", "", name), element("span", "", checkers(count(board))),
    element("b", "", pipLabel(board)));
  return row;
}

function lane(side, board, original, inspect) {
  const row = element("div", "lane " + side);
  for (let i = 5; i >= 0; --i) {
    const n = board[i];
    const point = element("button", "point");
    const player = side === "us" ? "You" : "Opponent";
    point.setAttribute("aria-label", player + ", point " + (i + 1) + ", " + checkers(n));
    point.setAttribute("aria-pressed", "false");
    point.dataset.side = side;
    point.dataset.index = i;
    point.classList.toggle("changed", n !== original[i]);
    point.onclick = () => inspect(side, i, point);
    const stack = element("span", "stack");
    stack.setAttribute("aria-hidden", "true");
    for (let j = 0; j < n; ++j) {
      stack.append(element("span", "checker", j === n - 1 && n > 1 ? n : ""));
    }
    point.append(element("span", "number", i + 1), stack);
    row.append(point);
  }
  return row;
}

export function renderBoard(node, puzzle, choice, inspect) {
  const { us, them, dice } = puzzle;
  const tray = element("div", "tray");
  const middle = element("div", "middle");
  const roll = element("div", "dice");
  roll.setAttribute("role", "img");
  roll.setAttribute("aria-label", "Your dice " + dice.join(" and "));
  roll.append(...dice.map(die));
  middle.append(element("span", "", "Your roll"), roll, element("span", "", "Off →"));
  tray.append(lane("them", them, them, inspect), middle, lane("us", choice ?? us, us, inspect));
  node.replaceChildren(rail("them", them), tray, rail("us", choice ?? us, !!choice));
}

export function choiceButton(board, before, onClick) {
  const button = element("button", "choice");
  const code = distances(board);
  button.dataset.play = code;
  button.setAttribute("aria-pressed", "false");
  button.onclick = () => onClick(board, button);
  const removed = count(before) - count(board);
  const tokens = element("span", "tokens");
  if (count(board)) {
    for (const value of code) tokens.append(element("span", "", value));
    tokens.setAttribute("aria-label", code);
  } else {
    tokens.textContent = "All off";
  }
  button.setAttribute("aria-label", code + ", " + removed + " off, " + pipLabel(board));
  button.append(element("i", "radio"), tokens, element("span", "", removed + " off"),
    element("span", "", pipLabel(board)));
  return button;
}
