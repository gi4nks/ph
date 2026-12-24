import { spawn } from "node:child_process";
import type { Plugin } from "@opencode-ai/plugin";

interface PendingPrompt {
  text: string;
  timestamp: string;
  agent?: string;
  model?: string;
}

interface SessionState {
  prompt: PendingPrompt | null;
  response: string;
  flushed: boolean;
}

/** Per-session state for pairing user prompts with assistant responses */
const sessions = new Map<string, SessionState>();

function textFromParts(parts: { type?: string; text?: string }[]): string {
  try {
    return parts
      .filter(p => p.type === 'text')
      .map(p => p.text || '')
      .join('')
      .trim();
  } catch { return ''; }
}

function phDebugEnabled(): boolean {
  const value = (process.env.PH_DEBUG ?? '').trim().toLowerCase();
  return value !== '' && value !== '0' && value !== 'false' && value !== 'no';
}

function debugDiag(message: string): void {
  if (phDebugEnabled()) {
    process.stderr.write(`ph hook debug: ${message}\n`);
  }
}

async function callPhLog(
  prompt: PendingPrompt,
  response: string,
  workdir: string,
): Promise<void> {
  if (!prompt.text || !response) return;

  const payload: Record<string, unknown> = {
    tool: 'opencode',
    prompt: prompt.text,
    response,
    workdir,
  };

  const meta: Record<string, unknown> = { source: 'plugin' };
  if (prompt.agent) meta.agent = prompt.agent;
  if (prompt.model) meta.model = prompt.model;
  payload.metadata = JSON.stringify(meta);

  const json = JSON.stringify(payload);
  const debug = phDebugEnabled();
  const child = spawn('ph', ['log'], {
    stdio: ['pipe', 'ignore', 'pipe'],
    detached: !debug,
  });
  const stderrChunks: Buffer[] = [];
  child.stderr?.on('data', (chunk: Buffer) => stderrChunks.push(chunk));
  const stderrText = () => Buffer.concat(stderrChunks).toString('utf8').trim();
  const exitLabel = (code: number | null, signal: NodeJS.Signals | null) =>
    code === null ? `signal=${signal ?? 'unknown'}` : `status=${code}`;

  child.stdin?.on('error', (err: Error) => {
    debugDiag(`tool=opencode stage=log status=stdin_error error=${err.message}`);
  });

  if (debug) {
    await new Promise<void>((resolve, reject) => {
      child.on('error', (err: Error) => {
        debugDiag(`tool=opencode stage=log status=spawn_error workdir=${workdir} error=${err.message}`);
        reject(new Error(`ph log failed to spawn: ${err.message}`));
      });
      child.on('close', (code, signal) => {
        const label = exitLabel(code, signal);
        const detail = stderrText();
        debugDiag(`tool=opencode stage=log ${label} workdir=${workdir}${detail ? ` error=${detail}` : ''}`);
        if (code === 0) resolve();
        else reject(new Error(`ph log failed: ${label}${detail ? `: ${detail}` : ''}`));
      });
      child.stdin?.end(json);
    });
    return;
  }

  child.on('error', (err: Error) => {
    debugDiag(`tool=opencode stage=log status=spawn_error workdir=${workdir} error=${err.message}`);
  });
  child.on('close', (code, signal) => {
    if (code !== 0) {
      const detail = stderrText();
      debugDiag(`tool=opencode stage=log ${exitLabel(code, signal)} workdir=${workdir}${detail ? ` error=${detail}` : ''}`);
    }
  });
  child.stdin?.end(json);
  child.unref();
}

async function flushSession(sessionID: string, directory: string): Promise<void> {
  const session = sessions.get(sessionID);
  if (!session || session.flushed || !session.prompt?.text || !session.response) return;
  session.flushed = true;
  await callPhLog(session.prompt, session.response, directory);
}

export const PhOpenCodePlugin: Plugin = async ({ directory }) => {
  return {
    "chat.message": async (input, output) => {
      try {
        const { sessionID, agent, model } = input;
        const { message, parts } = output;
        const role = (message as Record<string, unknown>).role;

        if (role === 'user') {
          await flushSession(sessionID, directory);

          const text = textFromParts(parts);
          if (text) {
            sessions.set(sessionID, {
              prompt: {
                text,
                timestamp: new Date().toISOString(),
                agent,
                model: model ? `${model.providerID}/${model.modelID}` : undefined,
              },
              response: '',
              flushed: false,
            });
          }
        } else if (role === 'assistant') {
          const existing = sessions.get(sessionID);
          if (!existing?.prompt) return;

          const text = textFromParts(parts);
          if (text) {
            sessions.set(sessionID, {
              ...existing,
              response: text,
              flushed: existing.flushed && existing.response === text,
            });
          }
        }
      } catch (err) {
        if (phDebugEnabled()) throw err;
      }
    },

    "experimental.text.complete": async (input, output) => {
      try {
        const session = sessions.get(input.sessionID);
        if (!session?.prompt) return;

        if (output.text) {
          sessions.set(input.sessionID, {
            ...session,
            response: output.text,
            flushed: false,
          });
          await flushSession(input.sessionID, directory);
        }
      } catch (err) {
        if (phDebugEnabled()) throw err;
      }
    },

    "event": async ({ event }) => {
      try {
        if (event?.type !== 'session.idle') return;
        const properties = (event as { properties?: { sessionID?: unknown } }).properties;
        const rawSessionId = properties?.sessionID ?? (event as { sessionID?: unknown }).sessionID;
        if (typeof rawSessionId === 'string' && rawSessionId) {
          await flushSession(rawSessionId, directory);
          return;
        }
        for (const sessionID of sessions.keys()) {
          await flushSession(sessionID, directory);
        }
      } catch (err) {
        if (phDebugEnabled()) throw err;
      }
    },
  };
};
