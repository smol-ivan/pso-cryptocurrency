# Changelog

## Unreleased

- Decisión: el periodo es 2021–2024 (1 461 retornos diarios desde el cierre del 31 de diciembre de 2020) con BTC, ETH, XRP, DOT, LTC, BCH, ADA, BNB, LINK y BSV. 2025–2026 queda como posible evaluación fuera de muestra, sin decidir.
- **afecta resultados: sí** (define los datos)

- Decisión: el ranking para elegir las criptomonedas es el snapshot histórico de CoinMarketCap del día anterior al inicio del periodo (o el último anterior), guardado en `data/rankings/`. Se fijan cuatro reglas para monedas que cambian de nombre, caen, desaparecen o tienen huecos.
- **afecta resultados: sí** (define los datos)

- Cambio: los parámetros del PSO pasan de ω = 0.8, c1 = 0.5, c2 = 0.9 (sin fuente) a ω = 0.72984, c1 = c2 = 1.49618 (Clerc y Kennedy, 2002). Se mantienen 50 partículas (Bratton y Kennedy, 2007). Se adoptan por su fuente; una comparación con datos sintéticos (10 activos, 30 seeds, 3 targets) confirma que no fallan: factibilidad de 30/30 en todos los casos.
- **afecta resultados: sí** (cambia el movimiento de las partículas en todas las corridas)

- Decisión: las criptomonedas se eligen con una regla fijada con información disponible al inicio del periodo: las 10 más grandes por capitalización en esa fecha, sin stablecoins, monedas envueltas ni en staking. Pendientes: periodo (mínimo dos años), fuente del ranking histórico y monedas que desaparecen. Se aplica al construir el dataset real (M5).
- **afecta resultados: sí** (define los datos)

- Decisión: una sola malla de targets para todas las configuraciones, desde el mayor de los dos retornos de mínimo riesgo (varianza y CVaR), obtenidos con la solución exacta, hasta la media máxima de los activos. Sustituye el plan de calcular el límite inferior con PSO en cada experimento. Se aplica en M3.
- **afecta resultados: sí** (define qué targets se corren)

- Decisión: CVaR será la segunda medida de riesgo (M4). Falta elegir α y verificar λ para esa medida.
- **afecta resultados: sí** (agrega configuraciones; las corridas con varianza no cambian)

- Decisión: se usará una solución exacta (QP para varianza, LP para CVaR) como referencia, y cada portafolio final se evaluará con ambas medidas de riesgo.
- **afecta resultados: no** (solo comparación y análisis)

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
