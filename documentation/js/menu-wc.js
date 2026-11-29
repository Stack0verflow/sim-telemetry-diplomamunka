'use strict';

customElements.define('compodoc-menu', class extends HTMLElement {
    constructor() {
        super();
        this.isNormalMode = this.getAttribute('mode') === 'normal';
    }

    connectedCallback() {
        this.render(this.isNormalMode);
    }

    render(isNormalMode) {
        let tp = lithtml.html(`
        <nav>
            <ul class="list">
                <li class="title">
                    <a href="index.html" data-type="index-link">sim-telemetry documentation</a>
                </li>

                <li class="divider"></li>
                ${ isNormalMode ? `<div id="book-search-input" role="search">
    <input type="text" placeholder="Type to search">
    <button type="button"
        class="search-input-clear"
        aria-label="Clear search"
        data-search-input-clear>&times;</button>
</div>
` : '' }
                <li class="chapter">
                    <a data-type="chapter-link" href="index.html"><span class="icon ion-ios-home"></span>Getting started</a>
                    <ul class="links">
                                <li class="link">
                                    <a href="overview.html" data-type="chapter-link">
                                        <span class="icon ion-ios-keypad"></span>Overview
                                    </a>
                                </li>

                            <li class="link">
                                <a href="index.html" data-type="chapter-link">
                                    <span class="icon ion-ios-paper"></span>
                                        README
                                </a>
                            </li>
                                <li class="link">
                                    <a href="architecture.html" data-type="chapter-link">
                                        <span class="icon ion-ios-git-branch"></span>Architecture
                                    </a>
                                </li>
                                <li class="link">
                                    <a href="dependencies.html" data-type="chapter-link">
                                        <span class="icon ion-ios-list"></span>Dependencies
                                    </a>
                                </li>
                                <li class="link">
                                    <a href="properties.html" data-type="chapter-link">
                                        <span class="icon ion-ios-apps"></span>Properties
                                    </a>
                                </li>

                    </ul>
                </li>
                    <li class="chapter">
                        <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#components-links"' :
                            'data-bs-target="#xs-components-links"' }>
                            <span class="icon ion-md-cog"></span>
                            <span>Components</span>
                            <span class="icon ion-ios-arrow-down"></span>
                        </div>
                        <ul class="links collapse " ${ isNormalMode ? 'id="components-links"' : 'id="xs-components-links"' }>
                            <li class="link">
                                <a href="components/AiChatPanel.html" data-type="entity-link" >AiChatPanel</a>
                            </li>
                            <li class="link">
                                <a href="components/AppComponent.html" data-type="entity-link" >AppComponent</a>
                            </li>
                            <li class="link">
                                <a href="components/Card.html" data-type="entity-link" >Card</a>
                            </li>
                            <li class="link">
                                <a href="components/ChallengeCard.html" data-type="entity-link" >ChallengeCard</a>
                            </li>
                            <li class="link">
                                <a href="components/ConfirmDialog.html" data-type="entity-link" >ConfirmDialog</a>
                            </li>
                            <li class="link">
                                <a href="components/CornerMapEditor.html" data-type="entity-link" >CornerMapEditor</a>
                            </li>
                            <li class="link">
                                <a href="components/Dashboard.html" data-type="entity-link" >Dashboard</a>
                            </li>
                            <li class="link">
                                <a href="components/DataCard.html" data-type="entity-link" >DataCard</a>
                            </li>
                            <li class="link">
                                <a href="components/DataField.html" data-type="entity-link" >DataField</a>
                            </li>
                            <li class="link">
                                <a href="components/FilterCard.html" data-type="entity-link" >FilterCard</a>
                            </li>
                            <li class="link">
                                <a href="components/GameCard.html" data-type="entity-link" >GameCard</a>
                            </li>
                            <li class="link">
                                <a href="components/LapComparison.html" data-type="entity-link" >LapComparison</a>
                            </li>
                            <li class="link">
                                <a href="components/LiveSession.html" data-type="entity-link" >LiveSession</a>
                            </li>
                            <li class="link">
                                <a href="components/Menu.html" data-type="entity-link" >Menu</a>
                            </li>
                            <li class="link">
                                <a href="components/Selector.html" data-type="entity-link" >Selector</a>
                            </li>
                            <li class="link">
                                <a href="components/SessionAnalysis.html" data-type="entity-link" >SessionAnalysis</a>
                            </li>
                            <li class="link">
                                <a href="components/SessionCard.html" data-type="entity-link" >SessionCard</a>
                            </li>
                            <li class="link">
                                <a href="components/Sessions.html" data-type="entity-link" >Sessions</a>
                            </li>
                            <li class="link">
                                <a href="components/Settings.html" data-type="entity-link" >Settings</a>
                            </li>
                            <li class="link">
                                <a href="components/SetupCard.html" data-type="entity-link" >SetupCard</a>
                            </li>
                            <li class="link">
                                <a href="components/SetupComparison.html" data-type="entity-link" >SetupComparison</a>
                            </li>
                            <li class="link">
                                <a href="components/Setups.html" data-type="entity-link" >Setups</a>
                            </li>
                            <li class="link">
                                <a href="components/StatCard.html" data-type="entity-link" >StatCard</a>
                            </li>
                            <li class="link">
                                <a href="components/Training.html" data-type="entity-link" >Training</a>
                            </li>
                            <li class="link">
                                <a href="components/TrainingCard.html" data-type="entity-link" >TrainingCard</a>
                            </li>
                            <li class="link">
                                <a href="components/WorkoutCard.html" data-type="entity-link" >WorkoutCard</a>
                            </li>
                        </ul>
                    </li>
                    <li class="chapter">
                        <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#classes-links"' :
                            'data-bs-target="#xs-classes-links"' }>
                            <span class="icon ion-ios-paper"></span>
                            <span>Classes</span>
                            <span class="icon ion-ios-arrow-down"></span>
                        </div>
                        <ul class="links collapse " ${ isNormalMode ? 'id="classes-links"' : 'id="xs-classes-links"' }>
                            <li class="link">
                                <a href="classes/SessionValidationError.html" data-type="entity-link" >SessionValidationError</a>
                            </li>
                        </ul>
                    </li>
                        <li class="chapter">
                            <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#injectables-links"' :
                                'data-bs-target="#xs-injectables-links"' }>
                                <span class="icon ion-md-arrow-round-down"></span>
                                <span>Injectables</span>
                                <span class="icon ion-ios-arrow-down"></span>
                            </div>
                            <ul class="links collapse " ${ isNormalMode ? 'id="injectables-links"' : 'id="xs-injectables-links"' }>
                                <li class="link">
                                    <a href="injectables/AiChat.html" data-type="entity-link" >AiChat</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/AppInitialization.html" data-type="entity-link" >AppInitialization</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Auth.html" data-type="entity-link" >Auth</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Car.html" data-type="entity-link" >Car</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Common.html" data-type="entity-link" >Common</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/CornerMap.html" data-type="entity-link" >CornerMap</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Game.html" data-type="entity-link" >Game</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/LocalModel.html" data-type="entity-link" >LocalModel</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Session.html" data-type="entity-link" >Session</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/SessionSynchronization.html" data-type="entity-link" >SessionSynchronization</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/SessionSynchronizationTriggers.html" data-type="entity-link" >SessionSynchronizationTriggers</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Setup.html" data-type="entity-link" >Setup</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/SetupSynchronization.html" data-type="entity-link" >SetupSynchronization</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Startup.html" data-type="entity-link" >Startup</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/SystemTray.html" data-type="entity-link" >SystemTray</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Track.html" data-type="entity-link" >Track</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/TrackLayout.html" data-type="entity-link" >TrackLayout</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/TrackMap.html" data-type="entity-link" >TrackMap</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/Training.html" data-type="entity-link" >Training</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/UnitConversion.html" data-type="entity-link" >UnitConversion</a>
                                </li>
                                <li class="link">
                                    <a href="injectables/User.html" data-type="entity-link" >User</a>
                                </li>
                            </ul>
                        </li>
                    <li class="chapter">
                        <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#interfaces-links"' :
                            'data-bs-target="#xs-interfaces-links"' }>
                            <span class="icon ion-md-information-circle-outline"></span>
                            <span>Interfaces</span>
                            <span class="icon ion-ios-arrow-down"></span>
                        </div>
                        <ul class="links collapse " ${ isNormalMode ? ' id="interfaces-links"' : 'id="xs-interfaces-links"' }>
                            <li class="link">
                                <a href="interfaces/AggregatedCornerMapTelemetry.html" data-type="entity-link" >AggregatedCornerMapTelemetry</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AiChatMessage.html" data-type="entity-link" >AiChatMessage</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AiChatTurn.html" data-type="entity-link" >AiChatTurn</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AiEngineError.html" data-type="entity-link" >AiEngineError</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AiErrorDetails.html" data-type="entity-link" >AiErrorDetails</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AiProvenance.html" data-type="entity-link" >AiProvenance</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AnalysisFeedback.html" data-type="entity-link" >AnalysisFeedback</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AnalysisFeedbackGroup.html" data-type="entity-link" >AnalysisFeedbackGroup</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AnalysisMetrics.html" data-type="entity-link" >AnalysisMetrics</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AnalysisStatusChangedEvent.html" data-type="entity-link" >AnalysisStatusChangedEvent</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ApiError.html" data-type="entity-link" >ApiError</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ApiFailureDetails.html" data-type="entity-link" >ApiFailureDetails</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ApiFailureLog.html" data-type="entity-link" >ApiFailureLog</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/AuthResponse.html" data-type="entity-link" >AuthResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Car.html" data-type="entity-link" >Car</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/CarCoordinates.html" data-type="entity-link" >CarCoordinates</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/CleanedSessionData.html" data-type="entity-link" >CleanedSessionData</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/CleanedStaticData.html" data-type="entity-link" >CleanedStaticData</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/CleanedTelemetry.html" data-type="entity-link" >CleanedTelemetry</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ConvertedUnit.html" data-type="entity-link" >ConvertedUnit</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/CornerDefinition.html" data-type="entity-link" >CornerDefinition</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/DailyChallenge.html" data-type="entity-link" >DailyChallenge</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/EditableCornerDefinition.html" data-type="entity-link" >EditableCornerDefinition</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/FontSizeDefinition.html" data-type="entity-link" >FontSizeDefinition</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Game.html" data-type="entity-link" >Game</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/GeneratedTrainingPlan.html" data-type="entity-link" >GeneratedTrainingPlan</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Lap.html" data-type="entity-link" >Lap</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LapTelemetryInput.html" data-type="entity-link" >LapTelemetryInput</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LocalAiHealthCheckResult.html" data-type="entity-link" >LocalAiHealthCheckResult</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LocalAiRuntimeInfo.html" data-type="entity-link" >LocalAiRuntimeInfo</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LocalModelCatalogInfo.html" data-type="entity-link" >LocalModelCatalogInfo</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LocalModelInfo.html" data-type="entity-link" >LocalModelInfo</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/LoginRequest.html" data-type="entity-link" >LoginRequest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ModelInstallEvent.html" data-type="entity-link" >ModelInstallEvent</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/ModelManagerError.html" data-type="entity-link" >ModelManagerError</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/OverallScores.html" data-type="entity-link" >OverallScores</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/PhysicsData.html" data-type="entity-link" >PhysicsData</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/PreparedSession.html" data-type="entity-link" >PreparedSession</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Sample.html" data-type="entity-link" >Sample</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Session.html" data-type="entity-link" >Session</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionAiAnalysis.html" data-type="entity-link" >SessionAiAnalysis</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionAiAnalysisOutput.html" data-type="entity-link" >SessionAiAnalysisOutput</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionAiAnalysisStatusEvent.html" data-type="entity-link" >SessionAiAnalysisStatusEvent</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionAiCoachingAction.html" data-type="entity-link" >SessionAiCoachingAction</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionApiAnalysisFeedback.html" data-type="entity-link" >SessionApiAnalysisFeedback</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionApiAnalysisMetric.html" data-type="entity-link" >SessionApiAnalysisMetric</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionApiLap.html" data-type="entity-link" >SessionApiLap</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionCanonicalMetadata.html" data-type="entity-link" >SessionCanonicalMetadata</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionData.html" data-type="entity-link" >SessionData</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionDeleteResponse.html" data-type="entity-link" >SessionDeleteResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionDeleteResult.html" data-type="entity-link" >SessionDeleteResult</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionFinalizedEvent.html" data-type="entity-link" >SessionFinalizedEvent</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionManifest.html" data-type="entity-link" >SessionManifest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionSyncMetadataUpdate.html" data-type="entity-link" >SessionSyncMetadataUpdate</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionSyncResponse.html" data-type="entity-link" >SessionSyncResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionSyncResult.html" data-type="entity-link" >SessionSyncResult</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionUpsertRequest.html" data-type="entity-link" >SessionUpsertRequest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionVisibilityChange.html" data-type="entity-link" >SessionVisibilityChange</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionVisibilityRequest.html" data-type="entity-link" >SessionVisibilityRequest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SessionVisibilityResponse.html" data-type="entity-link" >SessionVisibilityResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Setup.html" data-type="entity-link" >Setup</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupApiValue.html" data-type="entity-link" >SetupApiValue</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupDeleteResponse.html" data-type="entity-link" >SetupDeleteResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupDeleteResult.html" data-type="entity-link" >SetupDeleteResult</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupManifest.html" data-type="entity-link" >SetupManifest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupSyncMetadataUpdate.html" data-type="entity-link" >SetupSyncMetadataUpdate</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupSyncResponse.html" data-type="entity-link" >SetupSyncResponse</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupSyncResult.html" data-type="entity-link" >SetupSyncResult</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupUpsertRequest.html" data-type="entity-link" >SetupUpsertRequest</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupValue.html" data-type="entity-link" >SetupValue</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/SetupValueWithoutId.html" data-type="entity-link" >SetupValueWithoutId</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/StaticData.html" data-type="entity-link" >StaticData</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Telemetry.html" data-type="entity-link" >Telemetry</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Track.html" data-type="entity-link" >Track</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrackLayout.html" data-type="entity-link" >TrackLayout</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrackLayoutSVG.html" data-type="entity-link" >TrackLayoutSVG</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrackMapMarker.html" data-type="entity-link" >TrackMapMarker</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrackMapPoint.html" data-type="entity-link" >TrackMapPoint</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrackMapValueSegment.html" data-type="entity-link" >TrackMapValueSegment</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlan.html" data-type="entity-link" >TrainingPlan</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanAiEnhancement.html" data-type="entity-link" >TrainingPlanAiEnhancement</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanAiOutput.html" data-type="entity-link" >TrainingPlanAiOutput</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanAiStatusEvent.html" data-type="entity-link" >TrainingPlanAiStatusEvent</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanAiWeekEnhancement.html" data-type="entity-link" >TrainingPlanAiWeekEnhancement</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanAiWorkoutEnhancement.html" data-type="entity-link" >TrainingPlanAiWorkoutEnhancement</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanOption.html" data-type="entity-link" >TrainingPlanOption</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingPlanReview.html" data-type="entity-link" >TrainingPlanReview</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingProgress.html" data-type="entity-link" >TrainingProgress</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TrainingWeek.html" data-type="entity-link" >TrainingWeek</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/TyreTemperatures.html" data-type="entity-link" >TyreTemperatures</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/User.html" data-type="entity-link" >User</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/UserSettings.html" data-type="entity-link" >UserSettings</a>
                            </li>
                            <li class="link">
                                <a href="interfaces/Workout.html" data-type="entity-link" >Workout</a>
                            </li>
                        </ul>
                    </li>
                        <li class="chapter">
                            <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#pipes-links"' :
                                'data-bs-target="#xs-pipes-links"' }>
                                <span class="icon ion-md-funnel"></span>
                                <span>Pipes</span>
                                <span class="icon ion-ios-arrow-down"></span>
                            </div>
                            <ul class="links collapse " ${ isNormalMode ? 'id="pipes-links"' : 'id="xs-pipes-links"' }>
                                <li class="link">
                                    <a href="pipes/CapitalizePipe.html" data-type="entity-link" >CapitalizePipe</a>
                                </li>
                                <li class="link">
                                    <a href="pipes/GetDateSincePipe.html" data-type="entity-link" >GetDateSincePipe</a>
                                </li>
                                <li class="link">
                                    <a href="pipes/LapTimeFormatPipe.html" data-type="entity-link" >LapTimeFormatPipe</a>
                                </li>
                                <li class="link">
                                    <a href="pipes/RemoveWhiteSpacePipe.html" data-type="entity-link" >RemoveWhiteSpacePipe</a>
                                </li>
                                <li class="link">
                                    <a href="pipes/ReplaceSpecialCharactersPipe.html" data-type="entity-link" >ReplaceSpecialCharactersPipe</a>
                                </li>
                            </ul>
                        </li>
                    <li class="chapter">
                        <div class="simple menu-toggler" data-bs-toggle="collapse" ${ isNormalMode ? 'data-bs-target="#miscellaneous-links"'
                            : 'data-bs-target="#xs-miscellaneous-links"' }>
                            <span class="icon ion-ios-cube"></span>
                            <span>Miscellaneous</span>
                            <span class="icon ion-ios-arrow-down"></span>
                        </div>
                        <ul class="links collapse " ${ isNormalMode ? 'id="miscellaneous-links"' : 'id="xs-miscellaneous-links"' }>
                            <li class="link">
                                <a href="miscellaneous/enumerations.html" data-type="entity-link">Enums</a>
                            </li>
                            <li class="link">
                                <a href="miscellaneous/functions.html" data-type="entity-link">Functions</a>
                            </li>
                            <li class="link">
                                <a href="miscellaneous/typealiases.html" data-type="entity-link">Type aliases</a>
                            </li>
                            <li class="link">
                                <a href="miscellaneous/variables.html" data-type="entity-link">Variables</a>
                            </li>
                        </ul>
                    </li>
                        <li class="chapter">
                            <a data-type="chapter-link" href="routes.html"><span class="icon ion-ios-git-branch"></span>Routes</a>
                        </li>
                    <li class="chapter">
                        <a data-type="chapter-link" href="coverage.html"><span class="icon ion-ios-stats"></span>Documentation coverage</a>
                    </li>
                    <li class="divider"></li>
                    <li class="copyright">
                        Documentation generated using <a href="https://compodoc.app/" target="_blank" rel="noopener noreferrer">
                            <img data-src="images/compodoc-vectorise.png" class="img-responsive" data-type="compodoc-logo">
                        </a>
                    </li>
            </ul>
        </nav>
        `);
        this.innerHTML = tp.strings;
    }
});
