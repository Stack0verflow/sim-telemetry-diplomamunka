import { environment as productionEnvironment } from './environment.production';

export const environment = {
    ...productionEnvironment,
    apiBaseUrl: 'http://127.0.0.1:31415/api',
    apiAuthUrl: 'http://127.0.0.1:31415/api/auth',
};
