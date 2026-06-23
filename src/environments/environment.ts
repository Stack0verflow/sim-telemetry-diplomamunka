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
