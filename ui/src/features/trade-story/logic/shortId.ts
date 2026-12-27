/** An id of the engine is 36 characters: its end tells trades apart. */
const SHOWN = 8

export const shortId = (id: string): string => (id.length > SHOWN ? `…${id.slice(-SHOWN)}` : id)
