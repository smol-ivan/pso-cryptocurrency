# Notas para el reporte

Lugar único para lo que irá en el reporte: cada decisión metodológica con su
justificación, las alternativas descartadas y sus fuentes. La definición técnica
vigente está en [`PROJECT_CONTEXT.md`](PROJECT_CONTEXT.md); las referencias, en
[`references.bib`](references.bib) (las claves `@así` son las de ese archivo).

**Estado de las fuentes**

- **Verificada en el original:** alguien leyó el artículo y confirma lo que se le atribuye.
- **Solo fuente secundaria:** el dato viene de otro texto que lo cita. No citar en el reporte hasta verificarlo.
- **Sin fuente:** falta buscarla, o es una decisión propia que no la necesita (se indica cuál).

Hoy **ningún** artículo o libro está verificado en el original. Los rankings de CoinMarketCap son datos consultados directamente.

## Referencias por verificar en el original

Leer cada una (biblioteca de la UAM) antes de citarla y marcarla aquí.

- [ ] `@clerc2002`: la fórmula de χ, y que φ₁ = φ₂ = 2.05 da χ ≈ 0.7298.
- [ ] `@eberhart2000`: que la constricción equivale a un modelo de inercia con ω = χ y c = 2.05 χ. Revisar el redondeo: las fuentes secundarias dan 1.49445 y 1.49618.
- [ ] `@bratton2007`: enjambre de 50 partículas, y que su estándar usa topología de anillo.
- [ ] `@poli2009`: la condición de estabilidad y sus supuestos (c1 = c2, estancamiento).
- [ ] `@shi1999`: inercia lineal de 0.9 a 0.4, con c1 = c2 = 2.0. El valor 2.0 no apareció en ninguna fuente consultada.
- [ ] `@rockafellar2000`: que el CVaR es convexo en los pesos y se minimiza con un programa lineal. Confirmar también número y páginas: las fuentes no coinciden.
- [ ] `@nocedal2006`: que la penalización lineal es exacta si λ supera al multiplicador de Lagrange (capítulo 17).
- [ ] `@markowitz1952`: la varianza como medida de riesgo del portafolio.
- [ ] `@survivorship2022`: autores, y el sesgo de supervivencia de 0.93 % anual (ponderado por capitalización) y 62.19 % (pesos iguales).

## Parámetros del PSO

### Inercia y coeficientes de aceleración

- **Decisión (2026-12-24):** ω = 0.72984 y c1 = c2 = 1.49618.
- **Justificación:** son los coeficientes de constricción de Clerc y Kennedy (φ₁ = φ₂ = 2.05, χ = 0.72984) escritos como modelo de inercia: ω = χ y c = 2.05 χ. Se adoptan por tener fuente, no por ganar una comparación. Cumplen la condición de estabilidad de Poli: c1 + c2 = 2.99 < 3.35. Esa condición supone c1 = c2 y no considera nuestra reparación de pesos, así que es una guía, no una demostración.
- **Alternativas descartadas:** ω = 0.8, c1 = 0.5, c2 = 0.9, los valores anteriores, sin fuente.
- **Fuentes:** `@clerc2002`, `@eberhart2000`, `@poli2009`.
- **Estado:** solo fuente secundaria. El valor de χ sí se comprobó con la fórmula, en un test.
- **Sección sugerida:** Metodología, configuración del PSO.

**Evidencia: comparación con los valores anteriores.** Mismos retornos sintéticos
(10 activos, 730 días), 30 seeds, targets, 50 partículas y 100 iteraciones. La
diferencia es contra la mejor solución conocida, obtenida con corridas más largas
de ambas configuraciones.

| Target | Parámetros | Factibles | Diferencia media | Diferencia máxima | Desv. estándar del fitness | Última mejora (iteración media) |
|---|---|---|---|---|---|---|
| Holgado | anteriores | 30/30 | 0.12 % | 2.62 % | 1.6e-6 | 96.0 |
| | nuevos | 30/30 | 0.11 % | 2.62 % | 1.6e-6 | 97.0 |
| Intermedio | anteriores | 30/30 | 0.95 % | 10.62 % | 1.3e-5 | 95.4 |
| | nuevos | 30/30 | 0.46 % | 2.32 % | 3.9e-6 | 93.0 |
| Cercano al máximo | anteriores | 30/30 | 0.43 % | 5.64 % | 2.7e-5 | 91.0 |
| | nuevos | 30/30 | 0.27 % | 0.78 % | 6.8e-6 | 89.1 |

Muestra que los valores nuevos no fallan. Es un solo conjunto sintético, así que
no permite afirmar que sean mejores en general. Se repite con
`cargo run --release --example compare_inertia_parameters`.

### Tamaño del enjambre

- **Decisión (2026-12-24):** 50 partículas.
- **Justificación:** es el tamaño del PSO estándar de Bratton y Kennedy, a quienes se cita **solo por este valor**.
- **Alternativas descartadas:** ninguna evaluada. Si las curvas no se aplanan con los datos reales, se revisa junto con las iteraciones (M6).
- **Fuentes:** `@bratton2007`.
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Metodología, configuración del PSO.

### Topología

- **Decisión:** mejor global: todas las partículas conocen la mejor solución del enjambre.
- **Justificación:** el estándar de Bratton y Kennedy usa un **anillo**, que difunde la información despacio para no quedar atrapado en óptimos locales. Aquí no hay óptimos locales distintos del global: la varianza y el CVaR son convexos en los pesos, la penalización también, y el conjunto de portafolios permitidos es convexo. La convexidad no garantiza que el enjambre converja; por eso se compara con la solución exacta y se revisa el número de iteraciones.
- **Alternativas descartadas:** anillo. Sigue como tercer factor opcional; duplicaría las configuraciones.
- **Fuentes:** `@bratton2007` (diferencia de topología), `@rockafellar2000` (convexidad del CVaR).
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Metodología, configuración del PSO; limitaciones.

### Segundo modelo de velocidad (candidato para M4, sin decidir)

- **Propuesta:** inercia decreciente, lineal de 0.9 a 0.4, con c1 = c2 = 1.49618.
- **Justificación:** Shi y Eberhart usaron **c1 = c2 = 2.0**. Usar 1.49618 es una **adaptación nuestra** para que la inercia sea lo único que cambia y poder aislar su efecto; no debe presentarse como la configuración de ellos. Con c1 + c2 = 2.99, la condición de Poli solo se cumple para ω menor que 0.785: cerca del primer 23 % de la corrida queda fuera de la zona estable.
- **Alternativas descartadas:** factor de constricción, porque es algebraicamente idéntico al modelo de inercia con nuestros valores.
- **Fuentes:** `@shi1999`, `@poli2009`.
- **Estado:** solo fuente secundaria; el valor 2.0 no se ha confirmado en ninguna.
- **Sección sugerida:** Metodología, configuraciones comparadas.

### Inicialización

- **Decisión (2026-11-28):** posiciones uniformes sobre el conjunto de portafolios permitidos (Dirichlet(1): exponenciales normalizadas) y velocidad inicial cero.
- **Justificación:** cualquier portafolio es igual de probable como punto de partida. En una prueba con 10 activos fue mejor y cerca de 20 % más rápida para óptimos concentrados.
- **Alternativas descartadas:** normalizar uniformes U(0,1), que sesga hacia pesos iguales (con 20 activos, el peso mayor promedia 0.097 en vez de 0.180). En la misma prueba fue ligeramente mejor para óptimos diversificados.
- **Fuentes:** falta una para la generación de Dirichlet(1).
- **Estado:** sin fuente (falta buscarla).
- **Sección sugerida:** Metodología, configuración del PSO.

### Reparación de pesos y velocidad

- **Decisión (velocidad: 2026-11-28):** los pesos negativos se recortan a 0 y se normaliza para que sumen 1. La reparación solo cambia la posición; la velocidad conserva el paso que la partícula intentó dar.
- **Justificación:** garantiza portafolios sin ventas en corto y totalmente invertidos. Consecuencia: las normas de velocidad miden pasos intentados, no movimiento; en una prueba con 10 activos difirieron cerca de 25 %.
- **Alternativas descartadas:** usar como velocidad el desplazamiento real, o proyectar la velocidad para que sume 0 antes de mover. Esta última puede consultarse con el asesor.
- **Fuentes:** falta una para la reparación por recorte y normalización.
- **Estado:** sin fuente (falta buscarla).
- **Sección sugerida:** Metodología, manejo de restricciones.

### Criterio de paro

- **Decisión:** número fijo de iteraciones; el valor se define en M6.
- **Justificación:** todas las configuraciones reciben el mismo presupuesto. Con 100 iteraciones, la última mejora ocurre cerca de la 90, así que hay que revisar ese límite con los datos reales.
- **Alternativas descartadas:** ninguna; el paro por convergencia sigue como opcional.
- **Estado:** sin fuente (decisión propia).
- **Sección sugerida:** Metodología, diseño experimental.

## Formulación del problema

### Función objetivo y penalización

- **Decisión (λ: 2026-11-28):** minimizar F(w; τ) = riesgo(w) + λ · max(0, τ − r̄(w)), con λ = 50 para la varianza. Un portafolio es factible si le faltan a lo más 1e-6 para alcanzar el target.
- **Justificación:** la penalización lineal es exacta: si λ supera un umbral finito (la pendiente de la frontera), el óptimo coincide con el del problema con restricción. Se verifica para cada medida de riesgo y dataset. Con AAPL/NVDA, la pendiente fue ≈ 0.033 y λ ∈ {5, 50, 500} dio los mismos pesos.
- **Alternativas descartadas:** ninguna registrada.
- **Limitación:** con dos activos, un target que restringe casi fija los pesos. Hay que repetir la verificación con el dataset real y con CVaR, que tiene otras unidades.
- **Fuentes:** `@nocedal2006`.
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Metodología, formulación.

### Medidas de riesgo

- **Decisión (CVaR: 2026-12-22):** varianza poblacional (ddof = 0) y CVaR, la pérdida esperada en los peores días. Falta elegir α.
- **Justificación:** la varianza es la medida clásica y trata igual ganancias y pérdidas; el CVaR solo mira la cola de pérdidas. Ambas tienen solución exacta.
- **Alternativas descartadas:** la versión anterior en Python también tenía VaR, semivarianza y máximo drawdown. Se limitó a dos para que el diseño sea analizable.
- **Fuentes:** `@markowitz1952`, `@rockafellar2000`.
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Marco teórico; metodología, formulación.

### Solución exacta de referencia

- **Decisión (2026-12-22):** resolver los mismos problemas de forma exacta: programa cuadrático para varianza, lineal para CVaR.
- **Justificación:** permite medir la distancia al óptimo real, no solo la variación entre seeds. También responde por qué usar PSO: el proyecto compara configuraciones de PSO, y conocer el óptimo permite medir qué tan buena es cada una. No se afirma que PSO supere al método exacto. **Consultar con el asesor.**
- **Alternativas descartadas:** pesos iguales como única referencia; queda como opcional.
- **Fuentes:** `@rockafellar2000` para el caso de CVaR.
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Metodología, evaluación; discusión.

## Diseño experimental

### Malla de targets

- **Decisión (2026-12-22):** una sola malla para todas las configuraciones, con puntos equidistantes desde el mayor de los dos retornos de mínimo riesgo hasta la mayor media de los activos.
- **Justificación:** permite comparar target por target. Por debajo del retorno de mínimo riesgo, el target no restringe y todos dan el mismo portafolio.
- **Alternativas descartadas:** empezar en la menor media de los activos (repite el mismo portafolio), o calcular el límite inferior con PSO en cada experimento (daría mallas distintas).
- **Estado:** sin fuente (decisión propia).
- **Sección sugerida:** Metodología, diseño experimental.

### Evaluación cruzada

- **Decisión (2026-12-22):** cada portafolio final se evalúa con ambas medidas de riesgo.
- **Justificación:** el fitness de varianza y el de CVaR tienen unidades distintas y no se pueden comparar directamente.
- **Alternativas descartadas:** comparar los fitness entre medidas.
- **Estado:** sin fuente (decisión propia).
- **Sección sugerida:** Metodología, evaluación.

### Corridas completadas, infactibles y fallidas

- **Decisión (2026-12-23):** una corrida que no alcanza el target es un resultado válido e infactible, y cuenta en la tasa de factibilidad. Solo es fallida si hubo un error de ejecución, validación o base de datos.
- **Justificación:** descartar las infactibles ocultaría dónde fracasa una configuración.
- **Alternativas descartadas:** marcarlas como fallidas.
- **Estado:** sin fuente (decisión propia).
- **Sección sugerida:** Metodología, evaluación.

### Reproducibilidad

- **Decisión (2026-12-22):** guardar con cada experimento la matriz de retornos, la configuración y la versión del código; con cada corrida, el target y la seed.
- **Justificación:** con eso se repite una corrida bit a bit, aunque los precios se vuelvan a descargar (hay un test que lo comprueba).
- **Alternativas descartadas:** guardar solo la covarianza, que no alcanza para calcular el CVaR.
- **Estado:** sin fuente (decisión propia).
- **Sección sugerida:** Metodología, reproducibilidad.

## Datos

### Precios y retornos

- **Decisión:** cierres diarios de Yahoo Finance; solo fechas comunes a todos los activos; retornos **simples**. Cada retorno lleva la fecha de su precio final.
- **Justificación:** con retornos simples, el del portafolio es exactamente la suma ponderada de los retornos de sus activos.
- **Alternativas descartadas:** retornos logarítmicos, que usaba la versión en Python: su suma ponderada solo aproxima el retorno del portafolio.
- **Estado:** sin fuente. Falta una para los retornos simples y citar Yahoo Finance como origen de los datos.
- **Sección sugerida:** Metodología, datos.

### Unidades y anualización

- **Decisión (2026-11-28):** el optimizador trabaja por día. Solo al presentar se anualiza, con la convención aritmética: retorno × 365, varianza × 365, volatilidad × √365.
- **Justificación:** mantiene la forma de la frontera.
- **Alternativas descartadas:** la forma compuesta, que exagera el crecimiento con retornos volátiles y deforma la frontera.
- **Estado:** sin fuente (falta buscarla).
- **Sección sugerida:** Metodología, datos.

### Selección de criptomonedas

- **Decisión (2026-12-22; detalles 2026-12-24):** las 10 mayores por capitalización **el día anterior al inicio del periodo**, sin stablecoins, monedas envueltas ni en staking. El ranking sale del snapshot histórico de CoinMarketCap de ese día o, si no existe, del último anterior. Los primeros 30 lugares y el motivo de cada exclusión están en `data/rankings/`.
- **Justificación:** usa solo información disponible antes del primer retorno, para no elegir monedas porque ya sabemos que les fue bien. Las envueltas y en staking casi duplican a la moneda original.
- **Alternativas descartadas:** elegir las mayores de hoy (sesgo de selección); usar el snapshot del mismo día de inicio; la API de CoinGecko (su plan gratuito solo cubre 365 días); Coin Metrics (cubre menos monedas).
- **Orden real de los pasos (declararlo si se describe el proceso):** esta versión de la regla se registró **después** de una primera revisión exploratoria, en la que ya se habían visto precios y algunos rendimientos de Yahoo para las monedas del 1 de enero de 2019, 2021 y 2022. No se eligió por esos resultados, y para 2021 las 10 monedas son las mismas con el snapshot del 31 de diciembre que con el del 1 de enero.
- **Margen del último lugar:** Bitcoin SV entró en el décimo con 3 046 millones USD, contra 2 813 millones de Stellar (8 % más). La selección es sensible en ese lugar: un ranking de otro día u otra fuente podría cambiarla. Conviene mencionarlo en el reporte.
- **Fuentes:** `@coinmarketcap20201231`, `@coinmarketcap20221231`.
- **Estado:** rankings consultados directamente en la página. El resto es decisión propia.
- **Sección sugerida:** Metodología, datos.

### Periodo de estudio

- **Decisión (2026-12-24):** retornos diarios del 1 de enero de 2021 al 31 de diciembre de 2024: 1 461 por moneda, a partir de 1 462 cierres (el primero, el del 31 de diciembre de 2020). Monedas: BTC, ETH, XRP, DOT, LTC, BCH, ADA, BNB, LINK y BSV.
- **Justificación:** cubre subida, caída y recuperación, y da unas 73 observaciones en la cola para un CVaR con α = 95 %. Las 10 monedas tienen todos los días en Yahoo Finance.
- **Declarar en el reporte:** el periodo se eligió **conociendo** las etapas del mercado, justamente para cubrirlas; no es una elección a ciegas. Las monedas, en cambio, salen de la regla. Los resultados describen este periodo y no predicen otros.
- **Alternativas descartadas:** 2019–2022 (mercado más antiguo); 2022–2025 (exige decidir cómo tratar el colapso de LUNA); 2023–2025 (Yahoo no tiene la serie de MATIC antes del 30 de octubre de 2023, y su reemplazo, SHIB, tiene precios muy redondeados).
- **Sin decidir:** usar 2025–2026 para evaluar fuera de muestra.
- **Fuentes:** falta citar Yahoo Finance como origen de los precios, y una fuente para describir las etapas del mercado.
- **Estado:** sin fuente (decisión propia; falta respaldar las etapas).
- **Sección sugerida:** Metodología, datos; limitaciones.

### Monedas que cambian, caen o desaparecen

- **Decisión (2026-12-24):**
  1. Cambio de nombre o migración 1:1: es el mismo activo; se unen las series y se documenta la fecha.
  2. Cae mucho, pero sigue cotizando: se queda.
  3. La serie termina antes que el periodo o no está en Yahoo: se excluye, entra la siguiente del ranking y se reporta.
  4. Faltan días sueltos: se reportan; `build` debe fallar si hay huecos (pendiente) y se decide caso por caso.
- **Justificación:** quitar una moneda por lo que le pasó **después** introduce sesgo de supervivencia. La regla 3 conserva parte de ese sesgo, y hay que declararlo como limitación.
- **Alternativas descartadas:** excluir cualquier moneda con una caída extrema; rellenar los días faltantes.
- **Fuentes:** `@survivorship2022` para el tamaño del sesgo, en general; no se encontró un estudio de las 10 mayores.
- **Estado:** solo fuente secundaria.
- **Sección sugerida:** Metodología, datos; limitaciones.
