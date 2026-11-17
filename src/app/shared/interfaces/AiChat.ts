import { AiEngineError } from './LocalModel';

export type AiChatRole = 'user' | 'assistant';
export type AiChatMessageState =
    | 'pending'
    | 'complete'
    | 'failed'
    | 'cancelled';

export interface AiChatTurn {
    role: AiChatRole;
    content: string;
}

export interface AiChatMessage extends AiChatTurn {
    id: string;
    state: AiChatMessageState;
    grounded?: boolean;
}

export type AiChatWorkflowStatus =
    | 'idle'
    | 'routing'
    | 'queued'
    | 'loading'
    | 'retrieving_data'
    | 'thinking'
    | 'responding'
    | 'cancelling'
    | 'error';

export type AiChatEvent =
    | {
          type: 'status';
          workflowId: string;
          status: Exclude<
              AiChatWorkflowStatus,
              'idle' | 'cancelling' | 'error'
          >;
      }
    | { type: 'text_delta'; workflowId: string; text: string }
    | {
          type: 'completed';
          workflowId: string;
          text: string;
          grounded: boolean;
          thinkingMode: boolean;
      }
    | { type: 'cancelled'; workflowId: string }
    | { type: 'error'; workflowId: string; error: AiEngineError };
