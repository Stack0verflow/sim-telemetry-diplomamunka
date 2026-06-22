import { Lap } from '../app/shared/interfaces/Lap';

export const environment = {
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
    sessions: [
        {
            id: 'a1b2c3d4-5e6f-7g8h-9i0j-k1l2m3n4o5p6',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            layout_id: '9f60d2da-229b-439d-b533-b98918ce9c52',
            car_id: 'Porsche 911 GT2 RS Evo',
            status: 'finished',
            length: 2345678,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-04-14T14:30:00Z',
            ended_at: '2026-04-14T15:09:00Z',
            conditions: 'dry',
            average_temperature: 24.5,
            analysis_metrics: [
                {
                    metrics_type: 'steering smoothness',
                    value: 91,
                },
                {
                    metrics_type: 'throttle smoothness',
                    value: 87,
                },
                {
                    metrics_type: 'braking consistency',
                    value: 75,
                },
                {
                    metrics_type: 'lap consistency',
                    value: 77,
                },
                {
                    metrics_type: 'corner entry quality',
                    value: 76,
                },
                {
                    metrics_type: 'apex accuracy',
                    value: 73,
                },
            ],
            analysis_feedback: [
                {
                    feedback_type: 'strength',
                    message: 'smooth steering inputs',
                },
                {
                    feedback_type: 'strength',
                    message: 'strong corner entry control',
                },
                {
                    feedback_type: 'weakness',
                    message: 'inconsistent braking pressure',
                    severity: 'medium',
                },
                {
                    feedback_type: 'weakness',
                    message: 'throttle spikes on corner exit',
                    severity: 'low',
                },
                {
                    feedback_type: 'time loss',
                    message: '+0.182s',
                    corner: 3,
                    severity: 'low',
                },
                {
                    feedback_type: 'time loss',
                    message: '+0.247s',
                    corner: 7,
                    severity: 'medium',
                },
                {
                    feedback_type: 'tip',
                    message: 'brake 10-20m earlier before Turn 3 and Turn 7',
                },
                {
                    feedback_type: 'tip',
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
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            layout_id: '9f60d2da-229b-439d-b533-b98918ce9c52',
            car_id: 'Porsche 911 GT2 RS Evo',
            status: 'finished',
            length: 4567890,
            session_type: 'race',
            is_online: true,
            started_at: '2026-04-06T10:00:00Z',
            ended_at: '2026-04-06T11:16:00Z',
            conditions: 'changable',
            average_temperature: 17.2,
            analysis_metrics: [],
            analysis_feedback: [],
            laps: generateLaps(
                12,
                '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
                'c3d4e5f6-7g8h-9i0j-1k2l-m3n4o5p6q7r8',
                '5d3a2e24-2bc8-43e9-a004-a2c61dfb92bb',
            ),
        },
        {
            id: 'd4e5f6g7-8h9i-0j1k-2l3m-n4o5p6q7r8s9',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
            car_id: 'Porsche 991 GT3 R',
            status: 'finished',
            length: 6123456,
            session_type: 'race',
            is_online: false,
            started_at: '2026-04-09T18:20:00Z',
            ended_at: '2026-04-09T19:12:00Z',
            conditions: 'dry',
            average_temperature: 21.4,
            analysis_metrics: [],
            analysis_feedback: [],
            laps: generateLaps(
                10,
                '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
                'd4e5f6g7-8h9i-0j1k-2l3m-n4o5p6q7r8s9',
                'eb971be1-40eb-4d61-a85e-d95244f08f8b',
            ),
        },
    ],
    setups: [
        {
            id: 'ebfbbbac-cb40-4385-961e-709bb04d3062',
            name: 'Spa Race Setup',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            track_id: '24d0ad84-c1b5-4bc9-915c-356e5be1b257',
            car_id: 'Porsche 991 GT3 R',
            conditions: 'dry',
            created_at: '2026-04-10T14:30:00Z',
            last_updated_at: '2026-04-10T14:30:00Z',
            is_synced: true,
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
            name: 'Spa Good Setup',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            track_id: '24d0ad84-c1b5-4bc9-915c-356e5be1b257',
            car_id: 'Porsche 991 GT3 R',
            conditions: 'dry',
            created_at: '2026-04-08T14:30:00Z',
            last_updated_at: '2026-04-08T14:30:00Z',
            is_synced: false,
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
            name: 'Monza Endurance',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            track_id: '2cfa64f0-153a-49e9-a1fb-7889f2127abf',
            car_id: 'Porsche 991 GT3 R',
            conditions: 'dry',
            created_at: '2026-04-07T14:30:00Z',
            last_updated_at: '2026-04-07T14:30:00Z',
            is_synced: true,
            values: [],
        },
    ],
    trainingPlans: [
        {
            id: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            user_id: null,
            game_id: '333a5bc5-6cd8-409d-bff3-2e6dc696bddf',
            name: 'Foundation Skills',
            description: 'Learn the basics of racing',
            status: 'in progress',
            created_at: '2026-04-04T14:30:00Z',
            last_updated_at: '2026-04-14T14:30:00Z',
            started_at: '2026-04-04T14:30:00Z',
        },
    ],
    trainingWeeks: [
        {
            id: '0a358808-934d-4939-8990-934f80c9c0e4',
            training_id: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            week_number: 1,
            name: 'First steps',
            description: 'Get familiar with the game',
            status: 'finished',
            last_updated_at: '2026-04-11T14:30:00Z',
            started_at: '2026-04-04T14:30:00Z',
            ended_at: '2026-04-11T14:30:00Z',
        },
        {
            id: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            training_id: 'ac3b5183-687e-43f6-a0a9-8f0f63e426e8',
            week_number: 2,
            name: 'Consistent driving',
            description: 'Improve your consistency in braking and steering',
            status: 'in progress',
            last_updated_at: '2026-04-14T14:30:00Z',
            started_at: '2026-04-14T14:30:00Z',
        },
    ],
    workouts: [
        {
            id: 'f19b164f-78c8-4701-baf3-37df6ddf09f8',
            training_week_id: '0a358808-934d-4939-8990-934f80c9c0e4',
            order_number: 1,
            name: 'Track familiarization',
            description: `Drive 30 minutes in Monza to get a feeling of the game's physics.`,
            duration: 30,
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
            status: 'finished',
            last_updated_at: '2026-04-07T14:30:00Z',
            started_at: '2026-04-04T14:30:00Z',
            ended_at: '2026-04-07T14:30:00Z',
        },
        {
            id: 'fbc08aa0-cc02-45a4-905d-045b356e499d',
            training_week_id: '0a358808-934d-4939-8990-934f80c9c0e4',
            order_number: 2,
            name: 'Your first race',
            description:
                'Complete your first 30 minute race session in Monza. Adjust the AI difficulty so that you can follow them closely.',
            duration: 45,
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
            status: 'finished',
            last_updated_at: '2026-04-11T14:30:00Z',
            started_at: '2026-04-08T14:30:00Z',
            ended_at: '2026-04-11T14:30:00Z',
        },
        {
            id: 'cd5cc005-da47-4184-b0ef-66d6d96d8a9c',
            training_week_id: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            order_number: 1,
            name: 'Braking consistency',
            description:
                'Complete 10 laps in Monza where you brake within 100 metres in every corner.',
            duration: 20,
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
            status: 'finished',
            last_updated_at: '2026-04-13T14:30:00Z',
            started_at: '2026-04-12T14:30:00Z',
            ended_at: '2026-04-13T14:30:00Z',
        },
        {
            id: 'ba637493-8023-49e3-9dab-310dbfc6177a',
            training_week_id: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            order_number: 2,
            name: 'Lap time consistency',
            description:
                'Complete 10 consecutive laps in Monza, and keep the lap times within 1 second to your best lap.',
            duration: 30,
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
            status: 'finished',
            last_updated_at: '2026-04-14T14:30:00Z',
            started_at: '2026-04-13T15:30:00Z',
            ended_at: '2026-04-14T14:30:00Z',
        },
        {
            id: 'ba6a3671-75ee-447e-820e-2a696e96acae',
            training_week_id: 'ae2e93d1-12a4-4c87-8c20-d3be229025f1',
            order_number: 3,
            name: 'Race pace',
            description:
                'Complete a 30 minute race in Monza with a consistent race pace. Keep the lap times within 1 second to your best lap.',
            duration: 30,
            layout_id: '6dcae99e-0666-47c5-8284-1624ccbfe598',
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
    const baseLapTime = 95000;

    for (let i = 1; i <= count; i++) {
        const variation = Math.floor(Math.random() * 4500) - 1800;
        const lapTime = Math.max(baseLapTime + variation, baseLapTime - 5000);

        const lapSuffix = i.toString().padStart(3, '0');

        laps.push({
            id: `${sessionId.slice(0, 8)}-${sessionId.slice(9, 13)}-${sessionId.slice(14, 18)}-${lapSuffix}`,
            session_id: sessionId,
            lap_number: i,
            lap_time: lapTime,
            sector1_time: Math.floor(lapTime * 0.32),
            sector2_time: Math.floor(lapTime * 0.38),
            sector3_time: Math.floor(lapTime * 0.3),
            is_valid: i !== 3 && i !== 7,
            setup_id: 'ebfbbbac-cb40-4385-961e-709bb04d3062',
            track_conditions:
                i % 3 === 0 ? 'wet' : i % 5 === 0 ? 'damp' : 'dry',
            weather: ['clear', 'light clouds', 'heavy rain'][
                Math.floor(Math.random() * 3)
            ] as any,
            air_temperature: 18 + Math.random() * 8,
            track_temperature: 22 + Math.random() * 12,
            grip_level: ['low', 'medium', 'high'][
                Math.floor(Math.random() * 3)
            ] as any,
            rubber_level: parseFloat((0.3 + Math.random() * 0.7).toFixed(2)),
            wind_speed: parseFloat((Math.random() * 7).toFixed(1)),
            wind_direction: ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'][
                Math.floor(Math.random() * 8)
            ] as any,
        });
    }
    return laps;
}
