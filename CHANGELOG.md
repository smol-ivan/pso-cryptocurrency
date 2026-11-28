# Changelog

## Unreleased

- Cambio: la inicialización pasa de pesos U(0,1) normalizados (sesgados hacia 1/n) a Dirichlet(1), uniforme sobre el simplex. Con los datos actuales (AAPL/NVDA) la solución es la misma; el fitness cambia en el noveno dígito.
- **afecta resultados: sí** (cambia el punto de partida de todas las corridas)

- Decisión documentada: la reparación (recorte + normalización) solo modifica la posición; la velocidad guardada es el paso que la partícula intentó dar. Las normas de velocidad registradas miden pasos intentados, no movimiento real.
- **afecta resultados: no** (se mantiene el comportamiento actual)

- Convención documentada: todo el optimizador trabaja por periodo (diario); para presentar se anualiza con la convención aritmética (retorno × P, varianza × P, volatilidad × √P). Nuevo módulo `domain::annualization`; el CLI muestra los valores anualizados.
- **afecta resultados: no** (solo presentación)

- Decisión: λ = 50 se mantiene para varianza, ahora justificado (penalización lineal exacta: basta λ mayor que la pendiente de la frontera; con los datos actuales la pendiente es ≈ 0.033 y λ ∈ {5, 50, 500} da soluciones idénticas). Se define un procedimiento de verificación por medida de riesgo y dataset.
- **afecta resultados: no** (λ no cambia)

- Decisión: el barrido de targets irá desde el retorno del portafolio de mínimo riesgo (GMV, obtenido con una corrida PSO con target no restrictivo, una vez por experimento) hasta la media máxima de los activos. Antes se planeaba desde la media mínima, lo que repetía el GMV para todos los targets por debajo de su retorno. Se aplica al implementar el barrido (M3).
- **afecta resultados: sí** (define qué targets se corren)

## 0.2.0

- Estado actual del algoritmo: término social estándar con `best_position`, `Evaluation` con `shortfall`, recorder de iteraciones/partículas y esquema de resultados para experimentos.
- **afecta resultados: no**
