import { User } from './User';

export interface ApiError {
    error: {
        code: string;
        message: string;
        field?: string;
    };
}

export interface LoginRequest {
    username: string;
    password: string;
}

export interface AuthResponse {
    user: User;
}
