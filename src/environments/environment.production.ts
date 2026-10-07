export const environment = {
    apiBaseUrl: 'http://localhost:3000/api',
    apiAuthUrl: 'http://localhost:3000/api/auth',
    developerTools: false,
    layoutOffsets: [
        {
            trackName: 'barcelona',
            offset: 0.87,
        },
        {
            trackName: 'cota',
            offset: 0.53,
        },
        {
            trackName: 'donington',
            offset: 0.27,
        },
        {
            trackName: 'hungaroring',
            offset: 0.48,
        },
        {
            trackName: 'monza',
            offset: 0.44,
        },
        {
            trackName: 'red_bull_ring',
            offset: 0.36,
        },
        {
            trackName: 'silverstone',
            offset: 0.03,
        },
        {
            trackName: 'spa',
            offset: 0.052,
        },
    ],
    carClasses: {
        ACC: ['GT2', 'GT3', 'GT4'],
        LMU: ['GT3', 'LMP2', 'Hypercar'],
        'F1 20': ['F1'],
    },
};
