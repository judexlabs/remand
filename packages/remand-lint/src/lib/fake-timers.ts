import { getMemberChain, type EstreeNode } from "./ast.js";
import {
  getCallbackArg,
  getHookKind,
  isSingleTestCall,
  isSuiteCall,
  type RuleNode,
} from "./rule-utils.js";

type ScopeKind = "program" | "suite" | "test" | "setupHook" | "teardownHook" | "fn";

interface ScopeEntry {
  kind: ScopeKind;
  fakeTimers: boolean;
}

const FAKE_TIMER_OBJECTS = new Set(["vi", "jest"]);

function isFakeTimerCall(node: EstreeNode, method: "useFakeTimers" | "useRealTimers"): boolean {
  if (node.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(node["callee"]);
  return (
    chain !== null &&
    chain.length === 2 &&
    chain[0] !== undefined &&
    FAKE_TIMER_OBJECTS.has(chain[0]) &&
    chain[1] === method
  );
}

export interface FakeTimerTracker {
  isActive: () => boolean;
  visitors: {
    Program: () => void;
    CallExpression: (node: RuleNode) => void;
    FunctionDeclaration: (node: RuleNode) => void;
    FunctionExpression: (node: RuleNode) => void;
    ArrowFunctionExpression: (node: RuleNode) => void;
    "FunctionDeclaration:exit": () => void;
    "FunctionExpression:exit": () => void;
    "ArrowFunctionExpression:exit": () => void;
  };
}

/**
 * Track whether `vi.useFakeTimers()` / `jest.useFakeTimers()` is active in the current scope.
 */
export function createFakeTimerTracker(): FakeTimerTracker {
  const stack: ScopeEntry[] = [];
  const callbackKinds = new WeakMap<object, ScopeKind>();

  const current = (): ScopeEntry | undefined => stack[stack.length - 1];

  const enterFn = (node: RuleNode): void => {
    const kind = callbackKinds.get(node) ?? "fn";
    const parentActive = current()?.fakeTimers ?? false;
    stack.push({ kind, fakeTimers: parentActive });
  };

  const exitFn = (): void => {
    stack.pop();
  };

  const setContainerFakeTimers = (active: boolean): void => {
    const top = current();
    if (!top) {
      return;
    }
    top.fakeTimers = active;
    if (top.kind === "setupHook") {
      for (let i = stack.length - 2; i >= 0; i -= 1) {
        const entry = stack[i];
        if (entry && (entry.kind === "suite" || entry.kind === "program")) {
          entry.fakeTimers = active;
          break;
        }
      }
    }
  };

  const onCallExpression = (node: RuleNode): void => {
    if (isSuiteCall(node)) {
      const cb = getCallbackArg(node);
      if (cb) {
        callbackKinds.set(cb, "suite");
      }
      return;
    }
    if (isSingleTestCall(node)) {
      const cb = getCallbackArg(node);
      if (cb) {
        callbackKinds.set(cb, "test");
      }
      return;
    }
    const hookKind = getHookKind(node);
    if (hookKind !== null) {
      const cb = getCallbackArg(node);
      if (cb) {
        callbackKinds.set(cb, hookKind);
      }
      return;
    }
    if (isFakeTimerCall(node, "useFakeTimers")) {
      setContainerFakeTimers(true);
    } else if (isFakeTimerCall(node, "useRealTimers")) {
      setContainerFakeTimers(false);
    }
  };

  return {
    isActive: () => current()?.fakeTimers ?? false,
    visitors: {
      Program: () => {
        stack.length = 0;
        stack.push({ kind: "program", fakeTimers: false });
      },
      CallExpression: onCallExpression,
      FunctionDeclaration: enterFn,
      FunctionExpression: enterFn,
      ArrowFunctionExpression: enterFn,
      "FunctionDeclaration:exit": exitFn,
      "FunctionExpression:exit": exitFn,
      "ArrowFunctionExpression:exit": exitFn,
    },
  };
}
