import { Lap } from '../app/shared/interfaces/Lap';

export const environment = {
    games: [
        {
            id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            name: 'Assetto Corsa Competizione',
            abbreviation: 'ACC',
            location:
                'C:/Program Files/Steam/steamapps/common/Assetto Corsa Competizione',
            isAutoDetected: true,
            version: '1.9.4',
        },
        {
            id: '265127dd-2753-4437-b175-bffd6e18f132',
            name: 'Le Mans Ultimate',
            abbreviation: 'LMU',
            location:
                'C:/Program Files/Steam/steamapps/common/Le Mans Ultimate',
            isAutoDetected: true,
            version: '1.1.2.0',
        },
        {
            id: '4df3031e-681c-48f3-bd50-6d8c3cffae1b',
            name: 'F1 2020',
            abbreviation: 'F1 2020',
            location: 'C:/Program Files/Steam/steamapps/common/F1 2020',
            isAutoDetected: true,
            version: '1.16',
        },
    ],
    sessions: [
        {
            id: 'a1b2c3d4-5e6f-7g8h-9i0j-k1l2m3n4o5p6',
            userId: null,
            gameId: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            layoutId: '70e2e250-95cd-4626-b768-135b1f9315ba',
            carId: 'dea33ee5-b26a-4a4c-92aa-3ce348c1f5ad',
            status: 'finished',
            length: 2345678,
            type: 'practice',
            isOnline: false,
            startedAt: '2026-04-14T14:30:00Z',
            endedAt: '2026-04-14T15:09:00Z',
            conditions: 'dry',
            averageTemperature: 24.5,
            analysisMetrics: [
                {
                    type: 'steering smoothness',
                    value: 91,
                },
                {
                    type: 'throttle smoothness',
                    value: 87,
                },
                {
                    type: 'braking consistency',
                    value: 75,
                },
                {
                    type: 'lap consistency',
                    value: 77,
                },
                {
                    type: 'corner entry quality',
                    value: 76,
                },
                {
                    type: 'apex accuracy',
                    value: 73,
                },
            ],
            analysisFeedback: [
                {
                    type: 'strength',
                    message: 'smooth steering inputs',
                },
                {
                    type: 'strength',
                    message: 'strong corner entry control',
                },
                {
                    type: 'weakness',
                    message: 'inconsistent braking pressure',
                    severity: 'medium',
                },
                {
                    type: 'weakness',
                    message: 'throttle spikes on corner exit',
                    severity: 'low',
                },
                {
                    type: 'time loss',
                    message: '+0.182s',
                    corner: 3,
                    severity: 'low',
                },
                {
                    type: 'time loss',
                    message: '+0.247s',
                    corner: 7,
                    severity: 'medium',
                },
                {
                    type: 'tip',
                    message: 'brake 10-20m earlier before Turn 3 and Turn 7',
                },
                {
                    type: 'tip',
                    message: 'lift throttle instead of braking in Turn 10',
                },
            ],
            laps: generateLaps(
                15,
                '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
                'a1b2c3d4-5e6f-7g8h-9i0j-k1l2m3n4o5p6',
                '43b16aa9-28f3-4280-badf-9c2f20426b28',
            ),
        },
        {
            id: 'c3d4e5f6-7g8h-9i0j-1k2l-m3n4o5p6q7r8',
            userId: null,
            gameId: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            carId: 'dea33ee5-b26a-4a4c-92aa-3ce348c1f5ad',
            status: 'finished',
            length: 4567890,
            type: 'race',
            isOnline: true,
            startedAt: '2026-04-06T10:00:00Z',
            endedAt: '2026-04-06T11:16:00Z',
            conditions: 'changable',
            averageTemperature: 17.2,
            analysisMetrics: [],
            analysisFeedback: [],
            laps: generateLaps(
                12,
                '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
                'c3d4e5f6-7g8h-9i0j-1k2l-m3n4o5p6q7r8',
                '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb',
            ),
        },
        {
            id: 'd4e5f6g7-8h9i-0j1k-2l3m-n4o5p6q7r8s9',
            userId: null,
            gameId: '265127dd-2753-4437-b175-bffd6e18f132',
            layoutId: 'f4c3cc96-eb49-4843-a771-709ff8361999',
            carId: '1fb17b39-6748-47c5-bda0-12667a2aa459',
            status: 'finished',
            length: 6123456,
            type: 'race',
            isOnline: false,
            startedAt: '2026-04-09T18:20:00Z',
            endedAt: '2026-04-09T19:12:00Z',
            conditions: 'dry',
            averageTemperature: 21.4,
            analysisMetrics: [],
            analysisFeedback: [],
            laps: generateLaps(
                10,
                '265127dd-2753-4437-b175-bffd6e18f132',
                'd4e5f6g7-8h9i-0j1k-2l3m-n4o5p6q7r8s9',
                'eb971be1-40eb-4d61-a85e-d95244f08f8b',
            ),
        },
    ],
    tracks: [
        {
            id: '43b16aa9-28f3-4280-badf-9c2f20426b28',
            name: 'Circuit de Spa-Francorchamps',
            abbreviation: 'Spa',
            isClockWise: false,
        },
        {
            id: '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb',
            name: 'Autodromo Nazionale Monza',
            abbreviation: 'Monza',
            isClockWise: false,
        },
        {
            id: 'eb971be1-40eb-4d61-a85e-d95244f08f8b',
            name: 'Circuit de la Sarthe',
            abbreviation: 'Le Mans',
            isClockWise: false,
        },
    ],
    trackLayouts: [
        {
            id: '70e2e250-95cd-4626-b768-135b1f9315ba',
            trackId: '43b16aa9-28f3-4280-badf-9c2f20426b28',
            name: 'GP',
            length: 7004,
            turns: 21,
        },
        {
            id: 'd3220f80-566f-485e-9865-ed8a2d302907',
            trackId: '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb',
            name: 'GP',
            length: 5793,
            turns: 10,
        },
        {
            id: 'f4c3cc96-eb49-4843-a771-709ff8361999',
            trackId: 'eb971be1-40eb-4d61-a85e-d95244f08f8b',
            name: 'WEC',
            length: 13629,
            turns: 38,
        },
    ],
    cars: [
        {
            id: 'dea33ee5-b26a-4a4c-92aa-3ce348c1f5ad',
            name: 'Porsche 911 GT3 R',
            class: 'GT3',
        },
        {
            id: '1fb17b39-6748-47c5-bda0-12667a2aa459',
            name: 'Ferrari 499P',
            class: 'Hypercar',
        },
    ],
    setups: [
        {
            id: 'ebfbbbac-cb40-4385-961e-709bb04d3062',
            name: 'Spa Race Setup',
            userId: null,
            gameId: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            trackId: '43b16aa9-28f3-4280-badf-9c2f20426b28',
            carId: 'dea33ee5-b26a-4a4c-92aa-3ce348c1f5ad',
            conditions: 'dry',
            createdAt: '2026-04-10T14:30:00Z',
            lastUpdatedAt: '2026-04-10T14:30:00Z',
            isSynced: true,
            values: [
                // Aero
                {
                    category: 'Aero',
                    key: 'Front Wing',
                    value: 3,
                },
                {
                    category: 'Aero',
                    key: 'Rear Wing',
                    value: 5,
                },
                {
                    category: 'Aero',
                    key: 'Splitter',
                    value: 2,
                },
                {
                    category: 'Aero',
                    key: 'Ride Height (Front)',
                    value: 54,
                    unit: 'mm',
                },
                {
                    category: 'Aero',
                    key: 'Ride Height (Rear)',
                    value: 58,
                    unit: 'mm',
                },

                // Drivetrain
                {
                    category: 'Drivetrain',
                    key: 'Preload',
                    value: 80,
                    unit: 'Nm',
                },
                {
                    category: 'Drivetrain',
                    key: 'Differential',
                    value: 65,
                    unit: '%',
                },
                {
                    category: 'Drivetrain',
                    key: 'Brake Duct (Front)',
                    value: 3,
                },
                {
                    category: 'Drivetrain',
                    key: 'Brake Duct (Rear)',
                    value: 2,
                },

                // Suspension
                {
                    category: 'Suspension',
                    key: 'Springs (Front)',
                    value: 125000,
                    unit: 'N/m',
                },
                {
                    category: 'Suspension',
                    key: 'Springs (Rear)',
                    value: 145000,
                    unit: 'N/m',
                },
                {
                    category: 'Suspension',
                    key: 'Bump (Front)',
                    value: 7,
                },
                {
                    category: 'Suspension',
                    key: 'Rebound (Front)',
                    value: 8,
                },
                {
                    category: 'Suspension',
                    key: 'Bump (Rear)',
                    value: 6,
                },
                {
                    category: 'Suspension',
                    key: 'Rebound (Rear)',
                    value: 7,
                },
                {
                    category: 'Suspension',
                    key: 'ARB (Front)',
                    value: 4,
                },
                {
                    category: 'Suspension',
                    key: 'ARB (Rear)',
                    value: 3,
                },
                {
                    category: 'Suspension',
                    key: 'Camber (Front)',
                    value: -3.5,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Camber (Rear)',
                    value: -2.8,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Toe (Front)',
                    value: 0.05,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Toe (Rear)',
                    value: 0.15,
                    unit: '°',
                },

                // Tyres
                {
                    category: 'Tyres',
                    key: 'Pressure (FL)',
                    value: 27.5,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (FR)',
                    value: 27.5,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (RL)',
                    value: 26.8,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (RR)',
                    value: 26.8,
                    unit: 'PSI',
                },

                // Brakes
                {
                    category: 'Brakes',
                    key: 'Bias',
                    value: 58.5,
                    unit: '%',
                },
                {
                    category: 'Brakes',
                    key: 'Pressure',
                    value: 85,
                    unit: '%',
                },
            ],
        },
        {
            id: '1b4092cb-fe14-49e5-855f-89c02e447469',
            name: 'Monza Good Setup',
            userId: null,
            gameId: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            trackId: '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb',
            carId: 'dea33ee5-b26a-4a4c-92aa-3ce348c1f5ad',
            conditions: 'dry',
            createdAt: '2026-04-08T14:30:00Z',
            lastUpdatedAt: '2026-04-08T14:30:00Z',
            isSynced: false,
            values: [
                // Aero
                { category: 'Aero', key: 'Front Wing', value: 1 },
                { category: 'Aero', key: 'Rear Wing', value: 2 },
                { category: 'Aero', key: 'Splitter', value: 2 },
                {
                    category: 'Aero',
                    key: 'Ride Height (Front)',
                    value: 56,
                    unit: 'mm',
                },
                {
                    category: 'Aero',
                    key: 'Ride Height (Rear)',
                    value: 60,
                    unit: 'mm',
                },

                // Drivetrain
                {
                    category: 'Drivetrain',
                    key: 'Preload',
                    value: 85,
                    unit: 'Nm',
                },
                {
                    category: 'Drivetrain',
                    key: 'Differential',
                    value: 70,
                    unit: '%',
                },
                { category: 'Drivetrain', key: 'Brake Duct (Front)', value: 2 },
                { category: 'Drivetrain', key: 'Brake Duct (Rear)', value: 1 },

                // Suspension
                {
                    category: 'Suspension',
                    key: 'Springs (Front)',
                    value: 130000,
                    unit: 'N/m',
                },
                {
                    category: 'Suspension',
                    key: 'Springs (Rear)',
                    value: 150000,
                    unit: 'N/m',
                },
                { category: 'Suspension', key: 'Bump (Front)', value: 8 },
                { category: 'Suspension', key: 'Rebound (Front)', value: 9 },
                { category: 'Suspension', key: 'Bump (Rear)', value: 7 },
                { category: 'Suspension', key: 'Rebound (Rear)', value: 7 },
                { category: 'Suspension', key: 'ARB (Front)', value: 5 },
                { category: 'Suspension', key: 'ARB (Rear)', value: 4 },
                {
                    category: 'Suspension',
                    key: 'Camber (Front)',
                    value: -3.8,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Camber (Rear)',
                    value: -3.0,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Toe (Front)',
                    value: 0.03,
                    unit: '°',
                },
                {
                    category: 'Suspension',
                    key: 'Toe (Rear)',
                    value: 0.12,
                    unit: '°',
                },

                // Tyres
                {
                    category: 'Tyres',
                    key: 'Pressure (FL)',
                    value: 27,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (FR)',
                    value: 27,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (RL)',
                    value: 26.5,
                    unit: 'PSI',
                },
                {
                    category: 'Tyres',
                    key: 'Pressure (RR)',
                    value: 26.5,
                    unit: 'PSI',
                },

                // Brakes
                { category: 'Brakes', key: 'Bias', value: 60, unit: '%' },
                { category: 'Brakes', key: 'Pressure', value: 85, unit: '%' },
            ],
        },
        {
            id: 'c2934162-92a1-4ef4-86ca-1476e92404e5',
            name: 'Le Mans Endurance',
            userId: null,
            gameId: '265127dd-2753-4437-b175-bffd6e18f132',
            trackId: 'eb971be1-40eb-4d61-a85e-d95244f08f8b',
            carId: '1fb17b39-6748-47c5-bda0-12667a2aa459',
            conditions: 'dry',
            createdAt: '2026-04-07T14:30:00Z',
            lastUpdatedAt: '2026-04-07T14:30:00Z',
            isSynced: true,
            values: [],
        },
    ],
    trainingPlans: [
        {
            id: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            userId: null,
            gameId: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            name: 'Foundation Skills',
            description: 'Learn the basics of racing',
            status: 'in progress',
            createdAt: '2026-04-04T14:30:00Z',
            lastUpdatedAt: '2026-04-14T14:30:00Z',
            startedAt: '2026-04-04T14:30:00Z',
        },
    ],
    trainingWeeks: [
        {
            id: '0a358808-934d-4939-8990-934f80c9c0e4',
            trainingId: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            weekNumber: 1,
            name: 'First steps',
            description: 'Get familiar with the game',
            status: 'finished',
            lastUpdatedAt: '2026-04-11T14:30:00Z',
            startedAt: '2026-04-04T14:30:00Z',
            endedAt: '2026-04-11T14:30:00Z',
        },
        {
            id: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            trainingId: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            weekNumber: 2,
            name: 'Consistent driving',
            description: 'Improve your consistency in braking and steering',
            status: 'in progress',
            lastUpdatedAt: '2026-04-14T14:30:00Z',
            startedAt: '2026-04-14T14:30:00Z',
        },
    ],
    workouts: [
        {
            id: 'f19b164f-78c8-4701-baf3-37df6ddf09f8',
            trainingWeekId: '0a358808-934d-4939-8990-934f80c9c0e4',
            orderNumber: 1,
            name: 'Track familiarization',
            description: `Drive 30 minutes in Monza to get a feeling of the game's physics.`,
            duration: 30,
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            status: 'finished',
            lastUpdatedAt: '2026-04-07T14:30:00Z',
            startedAt: '2026-04-04T14:30:00Z',
            endedAt: '2026-04-07T14:30:00Z',
        },
        {
            id: 'fbc08aa0-cc02-45a4-905d-045b356e499d',
            trainingWeekId: '0a358808-934d-4939-8990-934f80c9c0e4',
            orderNumber: 2,
            name: 'Your first race',
            description:
                'Complete your first 30 minute race session in Monza. Adjust the AI difficulty so that you can follow them closely.',
            duration: 45,
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            status: 'finished',
            lastUpdatedAt: '2026-04-11T14:30:00Z',
            startedAt: '2026-04-08T14:30:00Z',
            endedAt: '2026-04-11T14:30:00Z',
        },
        {
            id: 'cd5cc005-da47-4184-b0ef-66d6d96d8a9c',
            trainingWeekId: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            orderNumber: 1,
            name: 'Braking consistency',
            description:
                'Complete 10 laps in Monza where you brake within 100 metres in every corner.',
            duration: 20,
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            status: 'finished',
            lastUpdatedAt: '2026-04-13T14:30:00Z',
            startedAt: '2026-04-12T14:30:00Z',
            endedAt: '2026-04-13T14:30:00Z',
        },
        {
            id: 'ba637493-8023-49e3-9dab-310dbfc6177a',
            trainingWeekId: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            orderNumber: 2,
            name: 'Lap time consistency',
            description:
                'Complete 10 consecutive laps in Monza, and keep the lap times within 1 second to your best lap.',
            duration: 30,
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            status: 'finished',
            lastUpdatedAt: '2026-04-14T14:30:00Z',
            startedAt: '2026-04-13T15:30:00Z',
            endedAt: '2026-04-14T14:30:00Z',
        },
        {
            id: 'ba6a3671-75ee-447e-820e-2a696e96acae',
            trainingWeekId: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            orderNumber: 3,
            name: 'Race pace',
            description:
                'Complete a 30 minute race in Monza with a consistent race pace. Keep the lap times within 1 second to your best lap.',
            duration: 30,
            layoutId: 'd3220f80-566f-485e-9865-ed8a2d302907',
            status: 'not started',
        },
    ],
};

// helper for generating laps
function generateLaps(
    count: number,
    gameId: string,
    sessionId: string,
    trackId: string,
): Lap[] {
    const laps: Lap[] = [];
    const baseLapTime =
        gameId === '333a5bc5-6cd8-409d-bff3-2e6dc696bddf'
            ? 95000
            : gameId === '265127dd-2753-4437-b175-bffd6e18f132'
              ? 210000
              : 85000;

    for (let i = 1; i <= count; i++) {
        const variation = Math.floor(Math.random() * 4500) - 1800;
        const lapTime = Math.max(baseLapTime + variation, baseLapTime - 5000);

        const lapSuffix = i.toString().padStart(3, '0');

        laps.push({
            id: `${sessionId.slice(0, 8)}-${sessionId.slice(9, 13)}-${sessionId.slice(14, 18)}-${lapSuffix}`,
            sessionId: sessionId,
            lapNumber: i,
            lapTime: lapTime,
            sector1Time: Math.floor(lapTime * 0.32),
            sector2Time: Math.floor(lapTime * 0.38),
            sector3Time: Math.floor(lapTime * 0.3),
            isValid: i !== 3 && i !== 7,
            setupId:
                trackId === '43b16aa9-28f3-4280-badf-9c2f20426b28'
                    ? 'ebfbbbac-cb40-4385-961e-709bb04d3062'
                    : gameId === '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb'
                      ? '1b4092cb-fe14-49e5-855f-89c02e447469'
                      : 'c2934162-92a1-4ef4-86ca-1476e92404e5',
            trackConditions: i % 3 === 0 ? 'wet' : i % 5 === 0 ? 'damp' : 'dry',
            weather: ['clear', 'light clouds', 'heavy rain'][
                Math.floor(Math.random() * 3)
            ] as any,
            airTemperature: 18 + Math.random() * 8,
            trackTemperature: 22 + Math.random() * 12,
            gripLevel: ['low', 'medium', 'high'][
                Math.floor(Math.random() * 3)
            ] as any,
            rubberLevel: parseFloat((0.3 + Math.random() * 0.7).toFixed(2)),
            windSpeed: parseFloat((Math.random() * 7).toFixed(1)),
            windDirection: ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'][
                Math.floor(Math.random() * 8)
            ] as any,
        });
    }
    return laps;
}
