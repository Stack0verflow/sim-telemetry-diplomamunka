import { User } from './User';

export interface ApiError {
    error: {
        code: string;
        message: string;
        field?: string;
    };
}

export type ApiFailureKind =
    | 'network'
    | 'unauthenticated'
    | 'server_configuration'
    | 'conflict'
    | 'api'
    | 'application';

export interface ApiFailureDetails {
    kind: ApiFailureKind;
    status: number | null;
    code: string | null;
    field: string | null;
    message: string;
    userMessage: string;
}

export interface ApiFailureLog {
    event: string;
    trigger: string;
    kind: ApiFailureKind;
    status: number | null;
    code: string | null;
    field: string | null;
    message: string;
}

export interface LoginRequest {
    username: string;
    password: string;
}

export interface AuthResponse {
    user: User;
}
